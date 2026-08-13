<script setup lang="ts">
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  ref,
  watch,
} from "vue";
import type { MenuEntry, MenuItemSpec, MenuSpec } from "../types";

const props = defineProps<{
  menus: MenuSpec[];
  disabled: Set<string>;
}>();
const emit = defineEmits<{ select: [id: string] }>();

const openIndex = ref(-1);
const activeItem = ref(-1);
const root = ref<HTMLElement | null>(null);

const openMenu = computed(() =>
  openIndex.value >= 0 ? props.menus[openIndex.value] : null,
);
/** Splits `文件(&F)` into the text around the accelerator letter. */
const titles = computed(() =>
  props.menus.map((menu) => {
    const at = menu.name.indexOf("&");
    if (at < 0) return { before: menu.name, key: "", after: "" };
    return {
      before: menu.name.slice(0, at),
      key: menu.name[at + 1] ?? "",
      after: menu.name.slice(at + 2),
    };
  }),
);
const isItem = (entry: MenuEntry): entry is MenuItemSpec =>
  !("separator" in entry);
const enabled = (entry: MenuEntry) =>
  isItem(entry) && !props.disabled.has(entry.id);

function close() {
  openIndex.value = -1;
  activeItem.value = -1;
}
function toggle(index: number) {
  openIndex.value = openIndex.value === index ? -1 : index;
  activeItem.value = -1;
}
/* Once a menu is open, sliding across the bar switches menus without a click,
 * which is what every native menu bar does. */
function hover(index: number) {
  if (openIndex.value >= 0 && openIndex.value !== index) {
    openIndex.value = index;
    activeItem.value = -1;
  }
}
function choose(entry: MenuEntry) {
  if (!isItem(entry) || !enabled(entry)) return;
  close();
  emit("select", entry.id);
}

function moveItem(direction: number) {
  const items = openMenu.value?.items ?? [];
  if (!items.length) return;
  let next = activeItem.value;
  for (let step = 0; step < items.length; step += 1) {
    next = (next + direction + items.length) % items.length;
    if (enabled(items[next])) {
      activeItem.value = next;
      return;
    }
  }
}

function onKeydown(event: KeyboardEvent) {
  if (openIndex.value < 0) {
    /* Alt+<mnemonic> opens the matching menu, like Win32 accelerators. */
    if (event.altKey && !event.ctrlKey && event.key.length === 1) {
      const key = event.key.toLowerCase();
      const index = titles.value.findIndex(
        (title) => title.key.toLowerCase() === key,
      );
      if (index >= 0) {
        event.preventDefault();
        openIndex.value = index;
        activeItem.value = -1;
      }
    }
    return;
  }
  const items = openMenu.value?.items ?? [];
  switch (event.key) {
    case "Escape":
      event.preventDefault();
      return close();
    case "ArrowDown":
      event.preventDefault();
      return moveItem(1);
    case "ArrowUp":
      event.preventDefault();
      return moveItem(-1);
    case "ArrowRight":
      event.preventDefault();
      openIndex.value = (openIndex.value + 1) % props.menus.length;
      activeItem.value = -1;
      return;
    case "ArrowLeft":
      event.preventDefault();
      openIndex.value =
        (openIndex.value - 1 + props.menus.length) % props.menus.length;
      activeItem.value = -1;
      return;
    case "Enter":
    case " ":
      if (activeItem.value >= 0) {
        event.preventDefault();
        choose(items[activeItem.value]);
      }
      return;
  }
}

function onPointerDown(event: PointerEvent) {
  if (openIndex.value >= 0 && !root.value?.contains(event.target as Node))
    close();
}

watch(openIndex, async (value) => {
  if (value < 0) return;
  await nextTick();
  root.value?.querySelector<HTMLElement>(".menu-popup")?.focus();
});

onMounted(() => {
  window.addEventListener("keydown", onKeydown);
  window.addEventListener("pointerdown", onPointerDown, true);
});
onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeydown);
  window.removeEventListener("pointerdown", onPointerDown, true);
});

defineExpose({ close });
</script>

<template>
  <nav ref="root" class="menu-bar">
    <div v-for="(menu, index) in menus" :key="menu.name" class="menu-root">
      <button
        type="button"
        :class="{ active: openIndex === index }"
        :aria-expanded="openIndex === index"
        @click="toggle(index)"
        @mouseenter="hover(index)"
      >
        <span>{{ titles[index].before }}</span
        ><u>{{ titles[index].key }}</u
        ><span>{{ titles[index].after }}</span>
      </button>
      <div
        v-if="openIndex === index"
        class="menu-popup"
        tabindex="-1"
        role="menu"
      >
        <template v-for="(entry, position) in menu.items">
          <hr v-if="'separator' in entry" :key="`sep-${position}`" />
          <button
            v-else
            :key="entry.id"
            type="button"
            role="menuitem"
            :data-id="entry.id"
            :class="{
              highlight: activeItem === position,
              danger: entry.danger,
            }"
            :disabled="!enabled(entry)"
            @click="choose(entry)"
            @mouseenter="activeItem = position"
          >
            <i class="menu-check">{{ entry.checked ? "✓" : "" }}</i>
            <span class="menu-label">{{ entry.label }}</span>
            <span v-if="entry.accel" class="menu-accel">{{ entry.accel }}</span>
          </button>
        </template>
      </div>
    </div>
    <slot />
  </nav>
</template>
