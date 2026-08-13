<script setup lang="ts">
import { computed, ref } from "vue";
import ModalShell from "./ModalShell.vue";

const props = defineProps<{ total: number; current: number; blockSize: number }>();
const emit = defineEmits<{ go: [address: number]; close: [] }>();

const text = ref(`0x${props.current.toString(16).toUpperCase()}`);
const unit = ref<"byte" | "block">("byte");

const parsed = computed(() => {
  const value = text.value.trim();
  if (!value) return null;
  const number = /^0x/i.test(value)
    ? Number.parseInt(value.slice(2), 16)
    : /^[0-9]+$/.test(value)
      ? Number.parseInt(value, 10)
      : Number.parseInt(value, 16);
  if (Number.isNaN(number) || number < 0) return null;
  const address = unit.value === "block" ? number * props.blockSize : number;
  return address < props.total ? address : null;
});

function submit() {
  if (parsed.value === null) return;
  emit("go", parsed.value);
  emit("close");
}
</script>

<template>
  <ModalShell
    :title="$t('dialog.goto.title')"
    icon="mdi:cursor-move"
    dialog-class="compact-dialog"
    @close="emit('close')"
    @submit="submit"
  >
    <label class="stack-field"
      >{{ $t("dialog.goto.field") }}
      <input
        v-model="text"
        class="mono"
        data-autofocus
        placeholder="0x001F0000"
        spellcheck="false"
    /></label>
    <div class="radio-row">
      <label class="check-row"
        ><input v-model="unit" type="radio" value="byte" />{{
          $t("dialog.goto.byteOffset")
        }}</label
      >
      <label class="check-row"
        ><input v-model="unit" type="radio" value="block" :disabled="!blockSize" />{{
          $t("dialog.goto.blockIndex")
        }}</label
      >
    </div>
    <p class="field-hint">
      {{
        parsed === null
          ? $t("dialog.goto.hint")
          : $t("dialog.goto.jumps", {
              address: `0x${parsed.toString(16).toUpperCase().padStart(8, "0")}`,
            })
      }}
    </p>
    <template #actions>
      <button type="button" class="secondary-button" @click="emit('close')">
        {{ $t("common.cancel") }}</button
      ><button
        type="button"
        class="primary-button"
        :disabled="parsed === null"
        @click="submit"
      >
        {{ $t("dialog.goto.go") }}
      </button>
    </template>
  </ModalShell>
</template>
