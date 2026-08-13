<script setup lang="ts">
import { ref } from "vue";

const props = defineProps<{
  orientation: "vertical" | "horizontal";
  value: number;
  min: number;
  max: number;
  /** Dragging towards the origin grows the pane when false. */
  inverted?: boolean;
}>();
const emit = defineEmits<{ update: [value: number] }>();

const dragging = ref(false);

function onPointerDown(event: PointerEvent) {
  const handle = event.currentTarget as HTMLElement;
  handle.setPointerCapture(event.pointerId);
  dragging.value = true;
  const origin = props.orientation === "vertical" ? event.clientX : event.clientY;
  const start = props.value;

  const move = (moveEvent: PointerEvent) => {
    const current =
      props.orientation === "vertical" ? moveEvent.clientX : moveEvent.clientY;
    const delta = (current - origin) * (props.inverted ? -1 : 1);
    emit("update", Math.min(props.max, Math.max(props.min, start + delta)));
  };
  const up = () => {
    dragging.value = false;
    handle.releasePointerCapture(event.pointerId);
    handle.removeEventListener("pointermove", move);
    handle.removeEventListener("pointerup", up);
  };
  handle.addEventListener("pointermove", move);
  handle.addEventListener("pointerup", up);
}

/* Keyboard resizing keeps the splitter reachable without a pointer. */
function onKeydown(event: KeyboardEvent) {
  const back = props.orientation === "vertical" ? "ArrowLeft" : "ArrowUp";
  const forward = props.orientation === "vertical" ? "ArrowRight" : "ArrowDown";
  if (event.key !== back && event.key !== forward) return;
  event.preventDefault();
  const step = (event.key === forward ? 16 : -16) * (props.inverted ? -1 : 1);
  emit("update", Math.min(props.max, Math.max(props.min, props.value + step)));
}
</script>

<template>
  <div
    class="split-handle"
    :class="[orientation, { dragging }]"
    role="separator"
    tabindex="0"
    :aria-orientation="orientation"
    :aria-valuenow="value"
    :aria-valuemin="min"
    :aria-valuemax="max"
    @pointerdown="onPointerDown"
    @keydown="onKeydown"
  ></div>
</template>
