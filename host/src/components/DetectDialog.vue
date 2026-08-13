<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { Icon } from "@iconify/vue";
import ModalShell from "./ModalShell.vue";
import type { DetectOutcome, DetectRequest, FlashKind } from "../types";

const props = defineProps<{
  busy: boolean;
  outcome: DetectOutcome | null;
  error: string;
  supported: boolean;
  connected: boolean;
  initialVoltageMv?: 1800 | 3300;
  /** Initial confirm clock in MHz (from target options). */
  initialClockMhz?: number;
  maxClockMhz: number;
}>();
const emit = defineEmits<{
  detect: [request: DetectRequest];
  apply: [model: string];
  close: [];
  updateVoltage: [voltageMv: 1800 | 3300];
}>();

const voltageMv = ref<1800 | 3300>(props.initialVoltageMv ?? 3300);
const kind = ref<FlashKind | "">("");
const idLength = ref(16);
const internalEcc = ref(true);
const clockMhz = ref(
  Math.min(
    props.maxClockMhz,
    Math.max(1, Math.round(props.initialClockMhz ?? 18)),
  ),
);
const selected = ref<string | null>(null);

watch(
  () => props.initialVoltageMv,
  (value) => {
    if (value) voltageMv.value = value;
  },
);

watch(
  () => props.outcome,
  async (outcome) => {
    if (!outcome?.candidates.length) {
      selected.value = null;
      return;
    }
    const preferred =
      outcome.candidates.find((chip) => chip.name === outcome.matched) ??
      outcome.candidates.find((chip) => chip.programmable) ??
      outcome.candidates[0];
    selected.value = preferred?.name ?? null;
    await nextTick();
    document
      .querySelector<HTMLButtonElement>(".detect-dialog .primary-button")
      ?.focus();
  },
);

const selectable = computed(() =>
  (props.outcome?.candidates ?? []).filter((chip) => chip.programmable),
);
const hasResult = computed(() => !!props.outcome);
const canUse = computed(
  () =>
    !!selected.value &&
    selectable.value.some((chip) => chip.name === selected.value),
);
const selectedLabel = computed(() => selected.value ?? "");

function setVoltage(next: 1800 | 3300) {
  voltageMv.value = next;
  emit("updateVoltage", next);
}

function run() {
  if (props.busy) return;
  emit("updateVoltage", voltageMv.value);
  const mhz = Math.min(
    props.maxClockMhz,
    Math.max(1, Math.round(Number(clockMhz.value) || 1)),
  );
  clockMhz.value = mhz;
  emit("detect", {
    voltageMv: voltageMv.value,
    kind: kind.value || null,
    idLength: idLength.value,
    internalEcc: internalEcc.value,
    maximumClockKhz: mhz * 1000,
  });
}

function useSelected() {
  if (!canUse.value || !selected.value) return;
  emit("apply", selected.value);
}

function onSubmit() {
  if (canUse.value) useSelected();
  else run();
}
</script>

<template>
  <ModalShell
    :title="$t('dialog.detect.title')"
    :subtitle="$t('dialog.detect.subtitle')"
    icon="mdi:crosshairs"
    dialog-class="detect-dialog"
    :submit-on-enter="!busy"
    @close="emit('close')"
    @submit="onSubmit"
  >
    <ol class="detect-steps">
      <li>{{ $t("dialog.detect.step.voltage") }}</li>
      <li>{{ $t("dialog.detect.step.probe") }}</li>
      <li>{{ $t("dialog.detect.step.use") }}</li>
    </ol>

    <fieldset>
      <legend>{{ $t("dialog.detect.legend.voltage") }}</legend>
      <div class="voltage-choice">
        <button
          type="button"
          :class="{ active: voltageMv === 1800 }"
          @click="setVoltage(1800)"
        >
          <strong>1.8 V</strong><span>{{ $t("dialog.detect.lowVoltage") }}</span></button
        ><button
          type="button"
          :class="{ active: voltageMv === 3300 }"
          @click="setVoltage(3300)"
        >
          <strong>3.3 V</strong><span>{{ $t("dialog.detect.standardVoltage") }}</span>
        </button>
      </div>
      <p class="inline-warning voltage-hint">
        <Icon icon="mdi:alert" />{{
          $t("dialog.detect.voltageWarn", { voltage: voltageMv / 1000 })
        }}
      </p>
    </fieldset>

    <details class="detect-advanced">
      <summary>{{ $t("dialog.detect.legend.probe") }}</summary>
      <div class="options-grid">
        <label class="stack-field"
          >{{ $t("dialog.detect.restrictTo")
          }}<select v-model="kind">
            <option value="">{{ $t("dialog.kind.all") }}</option>
            <option value="nor">{{ $t("dialog.kind.nor") }}</option>
            <option value="nand">{{ $t("dialog.kind.nand") }}</option>
          </select></label
        >
        <label class="stack-field"
          >{{ $t("dialog.detect.idLength")
          }}<input v-model.number="idLength" type="number" min="1" max="16"
        /></label>
        <label
          class="stack-field"
          :title="$t('dialog.detect.frequencyTip')"
          >{{ $t("dialog.detect.frequency")
          }}<input
            v-model.number="clockMhz"
            type="number"
            min="1"
            :max="maxClockMhz"
        /></label>
        <label class="check-row"
          ><input v-model="internalEcc" type="checkbox" />{{
            $t("dialog.detect.internalEcc")
          }}</label
        >
      </div>
    </details>

    <p v-if="!connected" class="inline-warning">
      <Icon icon="mdi:information" />{{ $t("dialog.detect.autoConnect") }}
    </p>
    <p v-if="!supported && connected" class="inline-warning">
      <Icon icon="mdi:alert" />{{ $t("dialog.detect.unsupported") }}
    </p>
    <p v-if="error" class="inline-error">
      <Icon icon="mdi:alert-circle" />{{ error }}
    </p>

    <div v-if="outcome" class="detect-result">
      <dl class="panel-facts wide">
        <dt>{{ $t("dialog.detect.fact.id") }}</dt>
        <dd class="mono">{{ outcome.id }}</dd>
        <dt>{{ $t("dialog.detect.fact.mode") }}</dt>
        <dd>{{ outcome.probeMode }}</dd>
        <dt>{{ $t("dialog.detect.fact.vio") }}</dt>
        <dd>{{ outcome.measuredVoltageMv }} mV</dd>
      </dl>
      <p v-if="!outcome.candidates.length" class="inline-warning">
        <Icon icon="mdi:alert" />{{
          $t("dialog.detect.noMatch", { voltage: outcome.voltageMv })
        }}
      </p>
      <template v-else>
        <p class="detect-pick-hint">{{ $t("dialog.detect.pickHint") }}</p>
        <table class="candidate-table">
          <thead>
            <tr>
              <th></th>
              <th>{{ $t("dialog.detect.column.model") }}</th>
              <th>{{ $t("dialog.detect.column.vendor") }}</th>
              <th>{{ $t("dialog.detect.column.type") }}</th>
              <th>{{ $t("dialog.detect.column.capacity") }}</th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="candidate in outcome.candidates"
              :key="candidate.name"
              :class="{
                muted: !candidate.programmable,
                selected: selected === candidate.name,
              }"
              @click="candidate.programmable && (selected = candidate.name)"
            >
              <td class="pick-cell">
                <input
                  type="radio"
                  name="detect-candidate"
                  :checked="selected === candidate.name"
                  :disabled="!candidate.programmable"
                  :title="candidate.programmable ? '' : candidate.support_reason"
                  @change="selected = candidate.name"
                />
              </td>
              <td>
                <strong>{{ candidate.name }}</strong>
                <span v-if="!candidate.programmable" class="muted-text">
                  · {{ $t("dialog.detect.idOnly") }}</span
                >
              </td>
              <td>{{ candidate.manufacturer.toUpperCase() }}</td>
              <td>{{ candidate.kind_label }}</td>
              <td>{{ candidate.capacity_label }}</td>
            </tr>
          </tbody>
        </table>
      </template>
    </div>

    <template #actions>
      <button type="button" class="secondary-button" @click="emit('close')">
        {{ $t("common.close") }}
      </button>
      <button
        v-if="hasResult"
        type="button"
        class="secondary-button"
        :disabled="busy"
        @click="run"
      >
        <Icon icon="mdi:refresh" />{{
          busy ? $t("dialog.detect.probing") : $t("dialog.detect.probeAgain")
        }}
      </button>
      <button
        v-if="canUse"
        type="button"
        class="primary-button"
        data-autofocus
        :disabled="busy"
        @click="useSelected"
      >
        <Icon icon="mdi:check" />{{
          $t("dialog.detect.useModel", { model: selectedLabel })
        }}
      </button>
      <button
        v-else
        type="button"
        class="primary-button"
        data-autofocus
        :disabled="busy"
        @click="run"
      >
        <Icon icon="mdi:crosshairs" />{{
          busy
            ? $t("dialog.detect.probing")
            : $t("dialog.detect.probeAt", { voltage: voltageMv / 1000 })
        }}
      </button>
    </template>
  </ModalShell>
</template>
