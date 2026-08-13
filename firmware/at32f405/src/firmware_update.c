#include "firmware_update.h"
#include "at32f402_405_flash.h"
#include "boot_control.h"
#include <string.h>

#define FLASH_SECTOR_SIZE 0x800U

typedef struct
{
    np_v3_firmware_manifest_t manifest;
    uint32_t base;
    uint32_t written;
    uint32_t erased;
    bool active;
} firmware_update_state_t;

static firmware_update_state_t update;

static bool erase_to(uint32_t end)
{
    uint32_t erase_end = (end + FLASH_SECTOR_SIZE - 1U) & ~(FLASH_SECTOR_SIZE - 1U);

    /* Erase lazily as data arrives; a partial update must not erase the rest
     * of the inactive slot before the host has sent it. */
    flash_unlock();
    while (update.erased < erase_end)
    {
        if (flash_sector_erase(update.base + update.erased) != FLASH_OPERATE_DONE)
        {
            flash_lock();
            return false;
        }
        update.erased += FLASH_SECTOR_SIZE;
    }
    flash_lock();
    return true;
}

static bool program(uint32_t address, const uint8_t *data, uint32_t size)
{
    /* Program and verify one word at a time.  The last short word remains
     * erased (0xff) in its unused bytes, matching flash programming rules. */
    flash_unlock();
    while (size != 0U)
    {
        uint32_t word = 0xffffffffU;
        uint32_t count = size > sizeof(word) ? sizeof(word) : size;
        memcpy(&word, data, count);
        if (flash_word_program(address, word) != FLASH_OPERATE_DONE ||
            *(const uint32_t *)address != word)
        {
            flash_lock();
            return false;
        }
        address += sizeof(word);
        data += count;
        size -= count;
    }
    flash_lock();
    return true;
}

bool firmware_update_begin(const np_v3_firmware_manifest_t *manifest)
{
    uint8_t inactive = boot_control_inactive_slot();

    memset(&update, 0, sizeof(update));
    /* Updates are always directed to the inactive slot so the running image
     * remains available if USB disconnects or validation fails. */
    if (manifest == NULL || manifest->magic != NP_FW_MANIFEST_MAGIC || manifest->target_slot > 1U ||
        manifest->target_slot != inactive || manifest->target_slot == NP_FIRMWARE_SLOT ||
        manifest->image_length == 0U || manifest->image_length > NP_AT32_APP_SLOT_SIZE)
        return false;

    update.manifest = *manifest;
    update.base = boot_control_slot_address((uint8_t)manifest->target_slot);
    update.active = true;
    return true;
}

bool firmware_update_write(uint32_t offset, const uint8_t *data, uint32_t size, uint32_t *accepted)
{
    if (!update.active || data == NULL || size == 0U || offset != update.written ||
        (offset & 3U) != 0U || size > update.manifest.image_length - update.written)
        return false;
    if (!erase_to(offset + size) || !program(update.base + offset, data, size))
    {
        update.active = false;
        return false;
    }
    update.written += size;
    if (accepted != NULL)
        *accepted = update.written;
    return true;
}

bool firmware_update_commit(void)
{
    bool valid;

    if (!update.active || update.written != update.manifest.image_length)
        return false;
    /* Only a complete image with a valid vector table and CRC becomes a
     * pending boot candidate; the bootloader will trial it on next reset. */
    valid = boot_control_vector_valid((uint8_t)update.manifest.target_slot) &&
            np_v3_crc32((const void *)update.base, update.manifest.image_length) ==
                update.manifest.image_crc32 &&
            boot_control_mark_pending((uint8_t)update.manifest.target_slot,
                                      update.manifest.image_length, update.manifest.image_crc32,
                                      update.manifest.version);
    update.active = false;
    return valid;
}

void firmware_update_abort(void)
{
    memset(&update, 0, sizeof(update));
}
