<script setup lang="ts">
import { computed, ref } from "vue";
import { Icon } from "@iconify/vue";
import ModalShell from "./ModalShell.vue";

defineProps<{ searching: boolean; status: string }>();
const emit = defineEmits<{
  search: [pattern: number[], backwards: boolean];
  close: [];
}>();

const mode = ref<"hex" | "text">("hex");
const text = ref("");

const pattern = computed<number[] | null>(() => {
  const value = text.value.trim();
  if (!value) return null;
  if (mode.value === "text") return [...new TextEncoder().encode(value)];
  const clean = value.replace(/(0x|[\s,;])/gi, "");
  if (!clean || clean.length % 2 || /[^0-9a-f]/i.test(clean)) return null;
  return clean.match(/../g)?.map((pair) => Number.parseInt(pair, 16)) ?? null;
});
const preview = computed(() =>
  pattern.value
    ? pattern.value
        .map((byte) => byte.toString(16).toUpperCase().padStart(2, "0"))
        .join(" ")
    : "",
);

function run(backwards: boolean) {
  if (pattern.value) emit("search", pattern.value, backwards);
}
</script>

<template>
  <ModalShell
    :title="$t('dialog.find.title')"
    :subtitle="$t('dialog.find.subtitle')"
    icon="mdi:magnify"
    dialog-class="compact-dialog"
    @close="emit('close')"
    @submit="run(false)"
  >
    <div class="radio-row">
      <label class="check-row"
        ><input v-model="mode" type="radio" value="hex" />{{
          $t("dialog.find.mode.hex")
        }}</label
      >
      <label class="check-row"
        ><input v-model="mode" type="radio" value="text" />{{
          $t("dialog.find.mode.text")
        }}</label
      >
    </div>
    <label class="stack-field"
      >{{ mode === "hex" ? $t("dialog.find.pattern") : $t("dialog.find.text") }}
      <input
        v-model="text"
        class="mono"
        data-autofocus
        spellcheck="false"
        :placeholder="mode === 'hex' ? 'DE AD BE EF' : 'U-Boot'"
    /></label>
    <p class="field-hint">
      {{
        pattern
          ? $tn("dialog.find.byteCount", pattern.length, { preview })
          : $t("dialog.find.hint")
      }}
    </p>
    <p v-if="status" class="inline-warning">
      <Icon icon="mdi:information" />{{ status }}
    </p>
    <template #actions>
      <button type="button" class="secondary-button" @click="emit('close')">
        {{ $t("common.close") }}</button
      ><button
        type="button"
        class="secondary-button"
        :disabled="!pattern || searching"
        @click="run(true)"
      >
        {{ $t("dialog.find.previous") }}</button
      ><button
        type="button"
        class="primary-button"
        :disabled="!pattern || searching"
        @click="run(false)"
      >
        {{ $t("dialog.find.next") }}
      </button>
    </template>
  </ModalShell>
</template>
