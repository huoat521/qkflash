<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref } from "vue";
import { Icon } from "@iconify/vue";

const props = withDefaults(
  defineProps<{
    title: string;
    subtitle?: string;
    icon?: string;
    iconClass?: string;
    dialogClass?: string;
    /** Enter confirms unless focus sits in a control that consumes it. */
    submitOnEnter?: boolean;
  }>(),
  { submitOnEnter: true },
);
const emit = defineEmits<{ close: []; submit: [] }>();

const dialog = ref<HTMLElement | null>(null);
const FOCUSABLE =
  'button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])';

function onKeydown(event: KeyboardEvent) {
  if (event.key === "Escape") {
    event.stopPropagation();
    event.preventDefault();
    return emit("close");
  }
  if (event.key === "Tab") {
    const nodes = [...(dialog.value?.querySelectorAll<HTMLElement>(FOCUSABLE) ?? [])];
    if (!nodes.length) return;
    const first = nodes[0];
    const last = nodes[nodes.length - 1];
    const active = document.activeElement as HTMLElement | null;
    if (event.shiftKey && (active === first || !dialog.value?.contains(active))) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && active === last) {
      event.preventDefault();
      first.focus();
    }
    return;
  }
  if (
    event.key === "Enter" &&
    props.submitOnEnter &&
    !event.shiftKey &&
    !(document.activeElement instanceof HTMLTextAreaElement) &&
    !(document.activeElement instanceof HTMLButtonElement)
  ) {
    event.preventDefault();
    emit("submit");
  }
}

onMounted(async () => {
  await nextTick();
  const target =
    dialog.value?.querySelector<HTMLElement>("[data-autofocus]") ??
    dialog.value?.querySelector<HTMLElement>(FOCUSABLE);
  target?.focus();
  document.addEventListener("keydown", onKeydown, true);
});
onBeforeUnmount(() => document.removeEventListener("keydown", onKeydown, true));
</script>

<template>
  <div class="modal-backdrop" @mousedown.self="emit('close')">
    <section
      ref="dialog"
      class="modal-dialog"
      :class="dialogClass"
      role="dialog"
      aria-modal="true"
      :aria-label="title"
    >
      <header>
        <Icon v-if="icon" :icon="icon" :class="iconClass" />
        <div class="modal-heading">
          <h3>{{ title }}</h3>
          <p v-if="subtitle">{{ subtitle }}</p>
        </div>
        <button
          type="button"
          class="icon-button close-button"
          :title="$t('shell.modal.close')"
          @click="emit('close')"
        >
          <Icon icon="mdi:close" />
        </button>
      </header>
      <div class="dialog-body"><slot /></div>
      <footer class="dialog-actions"><slot name="actions" /></footer>
    </section>
  </div>
</template>
