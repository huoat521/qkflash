<script setup lang="ts">
import { computed } from "vue";
import { Icon } from "@iconify/vue";
import ModalShell from "./ModalShell.vue";
import { t } from "../i18n";
import type { BufferState, ChipSummary, Operation, OperationPlan } from "../types";

const props = defineProps<{
  operation: Operation;
  auto: boolean;
  chip: ChipSummary | null;
  buffer: BufferState | null;
  plan: OperationPlan | null;
  planError: string;
  busy: boolean;
  rangeAddress: number;
  rangeLength: number;
  inputOffset: number;
  wholeChip: boolean;
  eraseWholeChip: boolean;
  hasSelection: boolean;
  /** Addressable capacity for the current mode (main or raw+OOB). */
  capacity: number;
}>();
const emit = defineEmits<{
  confirm: [];
  cancel: [];
  options: [];
  updateRange: [field: "address" | "length", value: number];
  updateInputOffset: [value: number];
  toggleWholeChip: [value: boolean];
  toggleEraseWholeChip: [value: boolean];
  useSelection: [];
}>();

const parse = (value: string) => {
  const text = value.trim();
  const parsed = /^0x/i.test(text)
    ? Number.parseInt(text.slice(2), 16)
    : Number.parseInt(text, 10);
  return Number.isNaN(parsed) ? 0 : Math.max(0, parsed);
};

const titles = computed<Record<Operation, string>>(() => ({
  read: t("dialog.run.title.read"),
  program: t("dialog.run.title.program"),
  verify: t("dialog.run.title.verify"),
  erase: t("dialog.run.title.erase"),
  "blank-check": t("dialog.run.title.blankCheck"),
}));
const destructive = computed(() => ["program", "erase"].includes(props.operation));
/* Full-chip toggle only applies to program/Auto erase-before-write. */
const showsEraseWholeChip = computed(
  () =>
    props.operation === "program" &&
    !!props.plan?.stages.some((stage) => stage.id === "erase"),
);
const ready = computed(() => !!props.plan && !props.planError);
const hex = (value: number) => `0x${value.toString(16).toUpperCase().padStart(8, "0")}`;
const size = (value: number) =>
  value >= 1048576
    ? `${(value / 1048576).toFixed(value % 1048576 ? 2 : 0)} MiB`
    : value >= 1024
      ? `${(value / 1024).toFixed(value % 1024 ? 1 : 0)} KiB`
      : `${value} B`;

/* Whole-chip program/verify silently clamps to capacity; surface that clearly. */
const bufferOverflow = computed(() => {
  if (!["program", "verify"].includes(props.operation) || !props.buffer) return null;
  const available = Math.max(0, props.buffer.size - props.inputOffset);
  const span = props.wholeChip ? props.capacity : props.rangeLength;
  if (span <= 0 || available <= span) return null;
  return {
    buffer: size(available),
    capacity: size(props.capacity),
    used: size(span),
    exceedsCapacity: available > props.capacity,
  };
});
</script>

<template>
  <ModalShell
    :title="auto ? $t('dialog.run.title.auto') : titles[operation]"
    :subtitle="
      chip
        ? `${chip.name} · ${chip.kind_label} · ${chip.capacity_label}`
        : $t('dialog.run.noChip')
    "
    :icon="destructive ? 'mdi:alert' : 'mdi:play-circle-outline'"
    :icon-class="destructive ? 'danger' : ''"
    dialog-class="run-dialog"
    @close="emit('cancel')"
    @submit="ready && !busy && emit('confirm')"
  >
    <fieldset class="range-fieldset">
      <legend>{{ $t("dialog.run.legend.range") }}</legend>
      <div class="range-row">
        <label class="stack-field"
          >{{ $t("dialog.run.field.start") }}
          <input
            class="mono"
            :value="hex(rangeAddress)"
            :disabled="wholeChip"
            @change="
              emit(
                'updateRange',
                'address',
                parse(($event.target as HTMLInputElement).value),
              )
            "
        /></label>
        <label class="stack-field"
          >{{ $t("common.length") }}
          <input
            class="mono"
            :value="rangeLength"
            :disabled="wholeChip"
            @change="
              emit(
                'updateRange',
                'length',
                parse(($event.target as HTMLInputElement).value),
              )
            "
        /></label>
      </div>
    </fieldset>

    <div class="range-options">
      <label class="check-row"
        ><input
          type="checkbox"
          :checked="wholeChip"
          @change="emit('toggleWholeChip', ($event.target as HTMLInputElement).checked)"
        />{{ $t("common.wholeChip") }}</label
      >
      <button
        type="button"
        class="link-button"
        :disabled="!hasSelection"
        :title="hasSelection ? '' : $t('dialog.run.selectFirst')"
        @click="emit('useSelection')"
      >
        {{ $t("common.useSelection") }}
      </button>
      <label v-if="showsEraseWholeChip" class="check-row"
        ><input
          type="checkbox"
          :checked="eraseWholeChip"
          @change="
            emit(
              'toggleEraseWholeChip',
              ($event.target as HTMLInputElement).checked,
            )
          "
        />{{ $t("dialog.run.eraseWholeChip") }}</label
      >
    </div>

    <dl v-if="['program', 'verify'].includes(operation)" class="panel-facts wide">
      <dt>{{ $t("dialog.run.fact.buffer") }}</dt>
      <dd>
        {{ buffer?.fileName ?? $t("common.none") }}
        <span v-if="buffer" class="muted-text">· {{ size(buffer.size) }}</span>
      </dd>
      <dt>{{ $t("dialog.run.fact.fileOffset") }}</dt>
      <dd class="offset-line">
        <input
          class="mono"
          :value="hex(inputOffset)"
          :disabled="!buffer"
          @change="
            emit('updateInputOffset', parse(($event.target as HTMLInputElement).value))
          "
        />
      </dd>
    </dl>

    <p v-if="bufferOverflow?.exceedsCapacity" class="inline-warning">
      <Icon icon="mdi:alert" />{{
        $t("dialog.run.bufferExceedsCapacity", {
          buffer: bufferOverflow.buffer,
          capacity: bufferOverflow.capacity,
          used: bufferOverflow.used,
        })
      }}
    </p>
    <p v-else-if="bufferOverflow" class="inline-warning">
      <Icon icon="mdi:alert" />{{
        $t("dialog.run.bufferExceedsRange", {
          buffer: bufferOverflow.buffer,
          used: bufferOverflow.used,
        })
      }}
    </p>
    <p v-if="planError" class="inline-error">
      <Icon icon="mdi:alert-circle" />{{ planError }}
    </p>

    <template #actions>
      <button type="button" class="link-button" @click="emit('options')">
        <Icon icon="mdi:tune" />{{ $t("common.options") }}
      </button>
      <span class="dialog-spacer"></span>
      <button type="button" class="secondary-button" @click="emit('cancel')">
        {{ $t("common.cancel") }}</button
      ><button
        type="button"
        class="primary-button"
        :class="{ destructive }"
        :disabled="busy || !ready"
        @click="emit('confirm')"
      >
        <Icon v-if="destructive" icon="mdi:alert" />{{
          busy ? $t("common.running") : $t("common.start")
        }}
      </button>
    </template>
  </ModalShell>
</template>
