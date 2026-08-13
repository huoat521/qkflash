<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref } from "vue";
import { Icon } from "@iconify/vue";

defineProps<{
  title: string;
  message: string;
  confirmLabel: string;
  destructive: boolean;
}>();
const emit = defineEmits<{ confirm: []; cancel: [] }>();

const cancelButton = ref<HTMLButtonElement | null>(null);

/* Destructive prompts start on Cancel so a stray Enter cannot erase a chip. */
function onKeydown(event: KeyboardEvent) {
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    emit("cancel");
  }
}
onMounted(async () => {
  await nextTick();
  cancelButton.value?.focus();
  document.addEventListener("keydown", onKeydown, true);
});
onBeforeUnmount(() => document.removeEventListener("keydown", onKeydown, true));
</script>

<template>
  <div class="dialog-backdrop" @mousedown.self="emit('cancel')">
    <section
      class="confirm-dialog"
      role="alertdialog"
      aria-modal="true"
      :aria-label="title"
    >
      <header>
        <Icon
          :icon="
            destructive
              ? 'mdi:alert'
              : 'mdi:shield-check'
          "
          :class="destructive ? 'danger' : ''"
        />
        <h2>{{ title }}</h2>
      </header>
      <p>{{ message }}</p>
      <div class="dialog-actions">
        <button
          ref="cancelButton"
          type="button"
          class="secondary-button"
          @click="emit('cancel')"
        >
          {{ $t("common.cancel") }}</button
        ><button
          type="button"
          class="primary-button"
          :class="{ destructive }"
          @click="emit('confirm')"
        >
          {{ confirmLabel }}
        </button>
      </div>
    </section>
  </div>
</template>
