<script setup lang="ts">
import { computed, ref } from "vue";
import { Icon } from "@iconify/vue";
import { t } from "../i18n";
import type { ChipSummary, FlashKind } from "../types";

const props = defineProps<{
  chips: ChipSummary[];
  chip: ChipSummary | null;
  detectedId: string;
  busy: boolean;
  kindFilter: FlashKind;
  vendorFilter: string;
}>();
const emit = defineEmits<{
  updateKind: [kind: FlashKind];
  updateVendor: [vendor: string];
  selectModel: [model: string];
  detect: [];
  find: [];
}>();

const collapsed = ref<Record<string, boolean>>({});
const toggle = (id: string) => (collapsed.value[id] = !collapsed.value[id]);

const vendors = computed(() => {
  const names = new Set<string>();
  for (const chip of props.chips)
    if (chip.kind === props.kindFilter && chip.programmable)
      names.add(chip.manufacturer || "OTHER");
  return [...names].sort();
});
const models = computed(() =>
  props.chips
    .filter(
      (chip) =>
        chip.kind === props.kindFilter &&
        chip.programmable &&
        (!props.vendorFilter || (chip.manufacturer || "OTHER") === props.vendorFilter),
    )
    .map((chip) => chip.name)
    .sort(),
);
const pageLabel = computed(() =>
  props.chip
    ? props.chip.oob_size
      ? `${props.chip.page_size} + ${props.chip.oob_size} B`
      : `${props.chip.page_size} B`
    : t("common.notSet"),
);
const blockLabel = computed(() =>
  props.chip
    ? props.chip.block_size >= 1024
      ? `${props.chip.block_size / 1024} KiB`
      : `${props.chip.block_size} B`
    : t("common.notSet"),
);
const blockCount = computed(() =>
  props.chip ? Math.floor(props.chip.total_size / props.chip.block_size) : 0,
);
const idMatch = computed(() => {
  if (!props.detectedId || !props.chip) return "unknown";
  const clean = (value: string) => value.replace(/[^0-9a-f]/gi, "").toLowerCase();
  return clean(props.detectedId).startsWith(clean(props.chip.jedec_id))
    ? "match"
    : "mismatch";
});
</script>

<template>
  <aside class="chip-panel">
    <section class="panel-block">
      <button type="button" class="panel-title" @click="toggle('chip')">
        <Icon
          :icon="
            collapsed.chip
              ? 'mdi:chevron-right'
              : 'mdi:chevron-down'
          "
        />{{ $t("chip.section.chip") }}
      </button>
      <div v-show="!collapsed.chip" class="panel-body">
        <label class="field"
          ><span>{{ $t("chip.field.type") }}</span>
          <select
            :value="kindFilter"
            :disabled="busy"
            @change="
              emit('updateKind', ($event.target as HTMLSelectElement).value as FlashKind)
            "
          >
            <option value="nor">SPI NOR</option>
            <option value="nand">SPI NAND</option>
          </select></label
        >
        <label class="field"
          ><span>{{ $t("chip.field.vendor") }}</span>
          <select
            :value="vendorFilter"
            :disabled="busy"
            @change="emit('updateVendor', ($event.target as HTMLSelectElement).value)"
          >
            <option value="">
              {{ $t("chip.option.allVendors", { count: vendors.length }) }}
            </option>
            <option v-for="vendor in vendors" :key="vendor" :value="vendor">
              {{ vendor }}
            </option>
          </select></label
        >
        <label class="field"
          ><span>{{ $t("chip.field.model") }}</span>
          <select
            :value="chip?.name ?? ''"
            :disabled="busy"
            @change="emit('selectModel', ($event.target as HTMLSelectElement).value)"
          >
            <option v-if="!chip" value="">{{ $t("chip.option.selectModel") }}</option>
            <option v-for="model in models" :key="model" :value="model">
              {{ model }}
            </option>
          </select></label
        >
        <div class="panel-actions">
          <button
            type="button"
            class="secondary-button"
            :disabled="busy"
            @click="emit('detect')"
          >
            <Icon icon="mdi:crosshairs" />{{ $t("chip.action.detect") }}</button
          ><button
            type="button"
            class="secondary-button"
            :disabled="busy"
            @click="emit('find')"
          >
            <Icon icon="mdi:database-search" />{{ $t("chip.action.find") }}
          </button>
        </div>
      </div>
    </section>

    <section class="panel-block">
      <button type="button" class="panel-title" @click="toggle('info')">
        <Icon
          :icon="
            collapsed.info
              ? 'mdi:chevron-right'
              : 'mdi:chevron-down'
          "
        />{{ $t("chip.section.info") }}
      </button>
      <dl v-show="!collapsed.info" class="panel-body panel-facts">
        <dt>{{ $t("chip.fact.capacity") }}</dt>
        <dd>{{ chip?.capacity_label ?? $t("common.notSet") }}</dd>
        <dt>{{ $t("chip.fact.page") }}</dt>
        <dd>{{ pageLabel }}</dd>
        <dt>{{ $t("chip.fact.block") }}</dt>
        <dd>{{ blockLabel }}{{ blockCount ? ` × ${blockCount}` : "" }}</dd>
        <dt>{{ $t("chip.fact.voltage") }}</dt>
        <dd>{{ chip?.voltage_label ?? $t("common.notSet") }}</dd>
        <dt>JEDEC</dt>
        <dd class="mono">{{ chip?.jedec_id || $t("common.notSet") }}</dd>
        <dt v-if="detectedId">{{ $t("chip.fact.detected") }}</dt>
        <dd v-if="detectedId" class="mono">
          <Icon
            v-if="idMatch !== 'unknown'"
            :icon="
              idMatch === 'match'
                ? 'mdi:check-circle'
                : 'mdi:alert'
            "
            :class="idMatch === 'match' ? 'ok' : 'warn'"
          />{{ detectedId }}
        </dd>
      </dl>
    </section>
  </aside>
</template>
