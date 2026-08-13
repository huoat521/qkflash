<script setup lang="ts">
import { computed, ref } from "vue";
import { Icon } from "@iconify/vue";
import { t } from "../i18n";
import type { DeviceSnapshot, PipelineOptions } from "../types";

const props = defineProps<{
  device: DeviceSnapshot;
  options: PipelineOptions;
  isNand: boolean;
  busy: boolean;
  maxClockMhz: number;
}>();
const emit = defineEmits<{
  updateOptions: [changes: Partial<PipelineOptions>];
}>();

const collapsed = ref({ target: false, nand: false });

const clockMhz = computed(() => Math.round(props.options.maximumClockKhz / 1000));
const busLabel = computed(() =>
  props.device.current_clock_khz
    ? `x${props.device.read_width} @ ${Math.round(props.device.current_clock_khz / 1000)} MHz`
    : t("chip.value.notConfigured"),
);
const voltageLabel = computed(() =>
  props.device.measured_voltage_mv
    ? `${props.device.measured_voltage_mv} mV`
    : t("common.notSet"),
);

function toggle(id: "target" | "nand") {
  collapsed.value[id] = !collapsed.value[id];
}
</script>

<template>
  <aside class="buffer-config-panel">
    <section class="panel-block">
      <button type="button" class="panel-title" @click="toggle('target')">
        <Icon :icon="collapsed.target ? 'mdi:chevron-right' : 'mdi:chevron-down'" />{{
          $t("chip.section.target")
        }}
      </button>
      <div v-show="!collapsed.target" class="panel-body">
        <dl class="panel-facts">
          <dt>VIO</dt>
          <dd>
            {{ voltageLabel }}
            <small v-if="device.selected_voltage_mv" class="muted-text">{{
              $t("chip.value.setVoltage", { value: device.selected_voltage_mv })
            }}</small>
          </dd>
          <dt>{{ $t("chip.fact.activeBus") }}</dt>
          <dd>{{ busLabel }}</dd>
        </dl>
        <label class="field"
          ><span>{{ $t("chip.field.width") }}</span>
          <select
            :value="String(options.preferredWidth)"
            :disabled="busy"
            @change="
              emit('updateOptions', {
                preferredWidth: Number(($event.target as HTMLSelectElement).value),
              })
            "
          >
            <option value="1">{{ $t("chip.width.x1") }}</option>
            <option value="2">{{ $t("chip.width.x2") }}</option>
            <option value="4">{{ $t("chip.width.x4") }}</option>
          </select></label
        >
        <label class="field"
          ><span>{{ $t("chip.field.maxMhz") }}</span>
          <input
            type="number"
            min="1"
            :max="maxClockMhz"
            :value="clockMhz"
            :disabled="busy"
            @change="
              emit('updateOptions', {
                maximumClockKhz: Math.min(
                  maxClockMhz * 1000,
                  Math.max(1000, Number(($event.target as HTMLInputElement).value) * 1000),
                ),
              })
            "
        /></label>
        <label class="check-row" :title="$t('chip.tip.adaptive')"
          ><input
            type="checkbox"
            :checked="options.adaptive"
            :disabled="busy"
            @change="
              emit('updateOptions', {
                adaptive: ($event.target as HTMLInputElement).checked,
              })
            "
          />{{ $t("chip.check.adaptive") }}</label
        >
        <label class="check-row" :title="$t('chip.tip.requireIdMatch')"
          ><input
            type="checkbox"
            :checked="options.requireIdMatch"
            :disabled="busy"
            @change="
              emit('updateOptions', {
                requireIdMatch: ($event.target as HTMLInputElement).checked,
              })
            "
          />{{ $t("chip.check.requireIdMatch") }}</label
        >
      </div>
    </section>

    <section class="panel-block">
      <button type="button" class="panel-title" @click="toggle('nand')">
        <Icon :icon="collapsed.nand ? 'mdi:chevron-right' : 'mdi:chevron-down'" />NAND
      </button>
      <div v-show="!collapsed.nand" class="panel-body">
        <p v-if="!isNand" class="field-hint">{{ $t("chip.hint.nandOnly") }}</p>
        <template v-else>
          <label class="field"
            ><span>{{ $t("chip.field.badBlock") }}</span>
            <select
              :value="options.badBlockPolicy"
              :disabled="busy"
              @change="
                emit('updateOptions', {
                  badBlockPolicy: ($event.target as HTMLSelectElement)
                    .value as PipelineOptions['badBlockPolicy'],
                })
              "
            >
              <option value="stop">{{ $t("chip.badBlock.stop") }}</option>
              <option value="skip-globally">
                {{ $t("chip.badBlock.skipGlobally") }}
              </option>
              <option value="partition-skip">
                {{ $t("chip.badBlock.partitionSkip") }}
              </option>
              <option value="physical">{{ $t("chip.badBlock.physical") }}</option>
            </select></label
          >
          <label class="check-row" :title="$t('chip.tip.raw')"
            ><input
              type="checkbox"
              :checked="options.raw"
              :disabled="busy"
              @change="
                emit('updateOptions', {
                  raw: ($event.target as HTMLInputElement).checked,
                })
              "
            />{{ $t("chip.check.raw") }}</label
          >
          <label class="check-row" :title="$t('chip.tip.internalEcc')"
            ><input
              type="checkbox"
              :checked="options.internalEcc"
              :disabled="busy || options.raw"
              @change="
                emit('updateOptions', {
                  internalEcc: ($event.target as HTMLInputElement).checked,
                })
              "
            />{{ $t("chip.check.internalEcc") }}</label
          >
          <p v-if="options.raw" class="field-hint warn">{{ $t("chip.hint.raw") }}</p>
        </template>
      </div>
    </section>
  </aside>
</template>
