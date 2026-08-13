<script setup lang="ts">
import { computed, ref } from "vue";
import ModalShell from "./ModalShell.vue";
import type { HexSelection } from "../types";

const props = defineProps<{
  /** Present when an existing buffer can be patched in place. */
  selection: HexSelection | null;
  bufferSize: number;
  capacity: number;
}>();
const emit = defineEmits<{
  fillSelection: [start: number, length: number, value: number];
  createBuffer: [size: number, value: number];
  close: [];
}>();

const canPatch = computed(() => !!props.selection && props.bufferSize > 0);
const target = ref<"selection" | "new">(canPatch.value ? "selection" : "new");
const valueText = ref("FF");
const sizeText = ref(String(props.capacity || props.bufferSize || 0));

const value = computed(() => {
  const parsed = Number.parseInt(valueText.value.replace(/^0x/i, ""), 16);
  return Number.isNaN(parsed) || parsed < 0 || parsed > 255 ? null : parsed;
});
const newSize = computed(() => {
  const parsed = Number.parseInt(sizeText.value, 10);
  return Number.isNaN(parsed) || parsed <= 0 ? null : parsed;
});
const valid = computed(() =>
  value.value === null
    ? false
    : target.value === "selection"
      ? canPatch.value
      : newSize.value !== null,
);
const size = (bytes: number) =>
  bytes >= 1048576
    ? `${(bytes / 1048576).toFixed(bytes % 1048576 ? 2 : 0)} MiB`
    : bytes >= 1024
      ? `${(bytes / 1024).toFixed(bytes % 1024 ? 1 : 0)} KiB`
      : `${bytes} B`;

function submit() {
  if (!valid.value || value.value === null) return;
  if (target.value === "selection" && props.selection)
    emit(
      "fillSelection",
      props.selection.start,
      props.selection.end - props.selection.start,
      value.value,
    );
  else if (newSize.value !== null) emit("createBuffer", newSize.value, value.value);
  emit("close");
}
</script>

<template>
  <ModalShell
    :title="$t('dialog.fill.title')"
    icon="mdi:format-color-fill"
    dialog-class="compact-dialog"
    @close="emit('close')"
    @submit="submit"
  >
    <div class="radio-column">
      <label class="check-row"
        ><input v-model="target" type="radio" value="selection" :disabled="!canPatch" />
        {{ $t("dialog.fill.target.selection") }}
        <small class="muted-text">{{
          selection
            ? `0x${selection.start.toString(16).toUpperCase()} · ${size(selection.end - selection.start)}`
            : $t("dialog.fill.noSelection")
        }}</small></label
      >
      <label class="check-row"
        ><input v-model="target" type="radio" value="new" />
        {{ $t("dialog.fill.target.new") }}</label
      >
    </div>

    <div class="field-grid">
      <label class="stack-field"
        >{{ $t("dialog.fill.byte") }}
        <input
          v-model="valueText"
          class="mono"
          data-autofocus
          maxlength="2"
          spellcheck="false"
      /></label>
      <label v-if="target === 'new'" class="stack-field"
        >{{ $t("dialog.fill.size") }}
        <input v-model="sizeText" class="mono" spellcheck="false"
      /></label>
    </div>
    <p class="field-hint">
      {{
        value === null
          ? $t("dialog.fill.hint.invalid")
          : target === "new" && newSize
            ? $t("dialog.fill.hint.create", {
                size: size(newSize),
                value: value.toString(16).toUpperCase().padStart(2, "0"),
              })
            : $t("dialog.fill.hint.patch", {
                value: value.toString(16).toUpperCase().padStart(2, "0"),
              })
      }}
    </p>

    <template #actions>
      <button type="button" class="secondary-button" @click="emit('close')">
        {{ $t("common.cancel") }}</button
      ><button type="button" class="primary-button" :disabled="!valid" @click="submit">
        {{ $t("dialog.fill.action") }}
      </button>
    </template>
  </ModalShell>
</template>
