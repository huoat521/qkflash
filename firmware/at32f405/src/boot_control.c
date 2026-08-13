#include "boot_control.h"
#include "at32f402_405.h"
#include "at32f402_405_flash.h"
#include "at32f402_405_wdt.h"
#include "np_protocol_v3.h"
#include <stddef.h>
#include <string.h>

#define META_MAGIC 0x4E504142U
#define META_FORMAT 1U
#define META_SECTOR_SIZE 0x800U

typedef struct
{
    uint32_t magic;
    uint32_t format;
    uint32_t sequence;
    uint8_t active_slot;
    uint8_t pending_slot;
    uint8_t trial_attempts;
    uint8_t reserved0;
    uint32_t image_size[2];
    uint32_t image_crc32[2];
    uint32_t image_version[2];
    uint32_t reserved[4];
    uint32_t crc32;
} boot_metadata_t;

static uint32_t metadata_crc(const boot_metadata_t *meta)
{
    return np_v3_crc32(meta, (uint32_t)offsetof(boot_metadata_t, crc32));
}

static bool metadata_valid(const boot_metadata_t *meta)
{
    return meta->magic == META_MAGIC && meta->format == META_FORMAT && meta->active_slot < 2U &&
           (meta->pending_slot < 2U || meta->pending_slot == NP_AT32_SLOT_NONE) &&
           meta->crc32 == metadata_crc(meta);
}

static void metadata_default(boot_metadata_t *meta)
{
    memset(meta, 0, sizeof(*meta));
    meta->magic = META_MAGIC;
    meta->format = META_FORMAT;
    meta->active_slot = boot_control_vector_valid(0U) ? 0U : 1U;
    meta->pending_slot = NP_AT32_SLOT_NONE;
    meta->crc32 = metadata_crc(meta);
}

static bool metadata_load(boot_metadata_t *meta, uint32_t *source)
{
    const boot_metadata_t *m0 = (const boot_metadata_t *)NP_AT32_METADATA0_ADDRESS;
    const boot_metadata_t *m1 = (const boot_metadata_t *)NP_AT32_METADATA1_ADDRESS;
    bool v0 = metadata_valid(m0);
    bool v1 = metadata_valid(m1);
    /* Metadata is a two-copy journal.  Keeping the previous copy intact
     * makes a power loss during the next write recoverable. */
    if (!v0 && !v1)
    {
        metadata_default(meta);
        if (source)
            *source = 0U;
        return false;
    }
    if (v1 && (!v0 || (int32_t)(m1->sequence - m0->sequence) > 0))
    {
        memcpy(meta, m1, sizeof(*meta));
        if (source)
            *source = NP_AT32_METADATA1_ADDRESS;
    }
    else
    {
        memcpy(meta, m0, sizeof(*meta));
        if (source)
            *source = NP_AT32_METADATA0_ADDRESS;
    }
    return true;
}

static bool metadata_save(boot_metadata_t *meta)
{
    uint32_t source = 0U;
    uint32_t target;
    (void)metadata_load(&(boot_metadata_t){0}, &source);
    /* Write the alternate sector so the currently valid copy remains a
     * rollback point until the new CRC-checked record is complete. */
    target =
        source == NP_AT32_METADATA0_ADDRESS ? NP_AT32_METADATA1_ADDRESS : NP_AT32_METADATA0_ADDRESS;
    ++meta->sequence;
    meta->magic = META_MAGIC;
    meta->format = META_FORMAT;
    meta->crc32 = metadata_crc(meta);
    flash_unlock();
    if (flash_sector_erase(target) != FLASH_OPERATE_DONE)
    {
        flash_lock();
        return false;
    }
    for (uint32_t offset = 0U; offset < sizeof(*meta); offset += 4U)
    {
        uint32_t word;
        memcpy(&word, (const uint8_t *)meta + offset, sizeof(word));
        if (flash_word_program(target + offset, word) != FLASH_OPERATE_DONE)
        {
            flash_lock();
            return false;
        }
    }
    flash_lock();
    return memcmp((const void *)target, meta, sizeof(*meta)) == 0;
}

uint32_t boot_control_slot_address(uint8_t slot)
{
    return slot == 0U ? NP_AT32_APP_A_ADDRESS : slot == 1U ? NP_AT32_APP_B_ADDRESS : 0U;
}

bool boot_control_vector_valid(uint8_t slot)
{
    uint32_t address = boot_control_slot_address(slot);
    const uint32_t *v = (const uint32_t *)address;
    /* Initial SP is conventionally the exclusive SRAM top (NP_AT32_SRAM_END).
     * Rejecting that value made FW_COMMIT fail for GCC-linked factory images. */
    return address != 0U && v[0] >= NP_AT32_SRAM_BASE && v[0] <= NP_AT32_SRAM_END &&
           (v[1] & 1U) != 0U && (v[1] & ~1U) >= address &&
           (v[1] & ~1U) < address + NP_AT32_APP_SLOT_SIZE;
}

uint8_t boot_control_inactive_slot(void)
{
    boot_metadata_t meta;
    metadata_load(&meta, NULL);
    return (uint8_t)(meta.active_slot ^ 1U);
}

uint8_t boot_control_select_app(void)
{
    boot_metadata_t meta;
    metadata_load(&meta, NULL);
    /* A pending slot gets one watchdog-supervised trial.  If it does not
     * confirm from the application, discard it and boot the last active slot. */
    if (meta.pending_slot < 2U)
    {
        if (meta.trial_attempts == 0U && boot_control_vector_valid(meta.pending_slot))
        {
            meta.trial_attempts = 1U;
            if (metadata_save(&meta))
                return meta.pending_slot;
        }
        meta.pending_slot = NP_AT32_SLOT_NONE;
        meta.trial_attempts = 0U;
        (void)metadata_save(&meta);
    }
    if (boot_control_vector_valid(meta.active_slot))
        return meta.active_slot;
    if (boot_control_vector_valid((uint8_t)(meta.active_slot ^ 1U)))
        return (uint8_t)(meta.active_slot ^ 1U);
    return NP_AT32_SLOT_NONE;
}

bool boot_control_mark_pending(uint8_t slot, uint32_t image_size, uint32_t image_crc32,
                               uint32_t version)
{
    boot_metadata_t meta;
    if (slot > 1U || slot != boot_control_inactive_slot() || image_size == 0U ||
        image_size > NP_AT32_APP_SLOT_SIZE || !boot_control_vector_valid(slot))
        return false;
    metadata_load(&meta, NULL);
    if (slot == meta.active_slot)
        return false;
    meta.image_size[slot] = image_size;
    meta.image_crc32[slot] = image_crc32;
    meta.image_version[slot] = version;
    meta.pending_slot = slot;
    meta.trial_attempts = 0U;
    return metadata_save(&meta);
}

bool boot_control_confirm_running(uint8_t slot)
{
    boot_metadata_t meta;
    if (slot > 1U)
        return false;
    metadata_load(&meta, NULL);
    if (meta.pending_slot == slot)
    {
        meta.active_slot = slot;
        meta.pending_slot = NP_AT32_SLOT_NONE;
        meta.trial_attempts = 0U;
        return metadata_save(&meta);
    }
    return meta.active_slot == slot;
}

void boot_control_start_trial_watchdog(void)
{
    wdt_register_write_enable(TRUE);
    wdt_divider_set(WDT_CLK_DIV_256);
    wdt_reload_value_set(4095U);
    while (wdt_flag_get(WDT_DIVF_UPDATE_FLAG | WDT_RLDF_UPDATE_FLAG) != RESET)
    {
    }
    wdt_counter_reload();
    wdt_enable();
}

void boot_control_watchdog_reload(void)
{
    wdt_counter_reload();
}
