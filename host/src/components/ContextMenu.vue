<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import type { MenuEntry, MenuItemSpec } from "../types";

const props = defineProps<{
  x: number;
  y: number;
  items: MenuEntry[];
  disabled: Set<string>;
}>();
const emit = defineEmits<{ select: [id: string]; close: [] }>();

const root = ref<HTMLElement | null>(null);
const size = ref({ width: 220, height: 0 });

const isItem = (entry: MenuEntry): entry is MenuItemSpec => !("separator" in entry);
const enabled = (entry: MenuEntry) => isItem(entry) && !props.disabled.has(entry.id);

/* Flip the popup back inside the window when it would overflow. */
const position = computed(() => ({
  left: `${Math.max(2, Math.min(props.x, window.innerWidth - size.value.width - 4))}px`,
  top: `${Math.max(2, Math.min(props.y, window.innerHeight - size.value.height - 4))}px`,
}));

function choose(entry: MenuEntry) {
  if (!isItem(entry) || !enabled(entry)) return;
  emit("select", entry.id);
  emit("close");
}
function onPointerDown(event: PointerEvent) {
  if (!root.value?.contains(event.target as Node)) emit("close");
}
function onKeydown(event: KeyboardEvent) {
  if (event.key === "Escape") emit("close");
}

onMounted(() => {
  if (root.value)
    size.value = {
      width: root.value.offsetWidth,
      height: root.value.offsetHeight,
    };
  window.addEventListener("pointerdown", onPointerDown, true);
  window.addEventListener("keydown", onKeydown);
});
onBeforeUnmount(() => {
  window.removeEventListener("pointerdown", onPointerDown, true);
  window.removeEventListener("keydown", onKeydown);
});
</script>

<template>
  <div ref="root" class="menu-popup context-menu" :style="position" role="menu">
    <template v-for="(entry, index) in items">
      <hr v-if="'separator' in entry" :key="`sep-${index}`" />
      <button
        v-else
        :key="entry.id"
        type="button"
        role="menuitem"
        :class="{ danger: entry.danger }"
        :disabled="!enabled(entry)"
        @click="choose(entry)"
      >
        <i class="menu-check">{{ entry.checked ? "✓" : "" }}</i>
        <span class="menu-label">{{ entry.label }}</span>
        <span v-if="entry.accel" class="menu-accel">{{ entry.accel }}</span>
      </button>
    </template>
  </div>
</template>
