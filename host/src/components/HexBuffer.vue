<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { Icon } from "@iconify/vue";
import { t, tn } from "../i18n";
import BufferConfigBar from "./BufferConfigBar.vue";
import type {
  BufferState,
  BytesPerRow,
  ChipSummary,
  DeviceSnapshot,
  HexSelection,
  PipelineOptions,
} from "../types";

const props = defineProps<{
  buffer: BufferState | null;
  chip: ChipSummary | null;
  device: DeviceSnapshot;
  options: PipelineOptions;
  raw: boolean;
  /** Byte window currently held by the parent. */
  bytes: number[];
  windowStart: number;
  total: number;
  bytesPerRow: BytesPerRow;
  fontSize: number;
  showAscii: boolean;
  selection: HexSelection | null;
  loading: boolean;
  editable: boolean;
  busy: boolean;
  maxClockMhz: number;
}>();
const emit = defineEmits<{
  requestWindow: [start: number, length: number];
  updateSelection: [selection: HexSelection | null];
  edit: [offset: number, bytes: number[]];
  contextMenu: [x: number, y: number];
  openBuffer: [];
  updateOptions: [changes: Partial<PipelineOptions>];
}>();

const isNand = computed(() => props.chip?.kind === "nand");

const OVERSCAN_ROWS = 24;
/* Chromium caps element height around 16.7M px; a 128 MiB image at 16 B/row
 * needs ~176M px of canvas, so large buffers must compress the scroll range. */
const MAX_CANVAS_HEIGHT = 16_000_000;

const scroller = ref<HTMLElement | null>(null);
const scrollTop = ref(0);
const viewportHeight = ref(400);
const viewportWidth = ref(900);
const caret = ref<number | null>(null);
const anchor = ref<number | null>(null);
const nibble = ref<{ address: number; high: number } | null>(null);

const rowHeight = computed(() => props.fontSize + 8);

/* The grid widths in styles.css are pure functions of the hex font size, so
 * the column count that fills the pane can be derived rather than measured. */
const perColumn = computed(() => props.fontSize * (props.showAscii ? 1.85 + 0.62 : 1.85));
const fixedWidth = computed(() => props.fontSize * 5.6 + (props.showAscii ? 9 : 0));
const columnCount = computed(() => {
  if (props.bytesPerRow !== "auto") return props.bytesPerRow;
  const usable = viewportWidth.value - fixedWidth.value - 6;
  const fits = Math.floor(usable / perColumn.value);
  /* Snap down to a power of two so row starts stay on round addresses and
   * page boundaries keep landing at the beginning of a row. */
  let columns = 8;
  while (columns * 2 <= Math.min(128, fits)) columns *= 2;
  return columns;
});

const totalRows = computed(() => Math.max(1, Math.ceil(props.total / columnCount.value)));
const trueHeight = computed(() => totalRows.value * rowHeight.value);
const canvasHeight = computed(() => Math.min(trueHeight.value, MAX_CANVAS_HEIGHT));
const maxScrollTop = computed(() => Math.max(0, canvasHeight.value - viewportHeight.value));
const maxLogicalScroll = computed(() => Math.max(0, trueHeight.value - viewportHeight.value));
/* Map the compressed thumb position onto the full logical range so the bottom
 * of the scrollbar lands on the last page (scale*scrollTop overshoots/jitters). */
const logicalScrollTop = computed(() => {
  const maxS = maxScrollTop.value;
  if (maxS <= 0) return 0;
  const top = scrollTop.value >= maxS - 1 ? maxS : scrollTop.value;
  return (top / maxS) * maxLogicalScroll.value;
});
const rowsInView = computed(() =>
  Math.max(1, Math.ceil(viewportHeight.value / rowHeight.value) + 1),
);
const maxFirstRow = computed(() => Math.max(0, totalRows.value - rowsInView.value));
const firstRow = computed(() =>
  Math.max(
    0,
    Math.min(maxFirstRow.value, Math.floor(logicalScrollTop.value / rowHeight.value)),
  ),
);
const visibleRowCount = computed(() =>
  Math.min(totalRows.value - firstRow.value, rowsInView.value),
);

function scrollTopFromLogical(logical: number): number {
  const maxL = maxLogicalScroll.value;
  const maxS = maxScrollTop.value;
  if (maxL <= 0 || maxS <= 0) return 0;
  return (Math.max(0, Math.min(maxL, logical)) / maxL) * maxS;
}

const hasData = computed(() => props.total > 0 && !!props.bytes.length);

const hex2 = (value: number) => value.toString(16).toUpperCase().padStart(2, "0");
const hex8 = (value: number) => value.toString(16).toUpperCase().padStart(8, "0");
const size = (value: number) =>
  value >= 1048576
    ? `${(value / 1048576).toFixed(value % 1048576 ? 2 : 0)} MiB`
    : value >= 1024
      ? `${(value / 1024).toFixed(value % 1024 ? 1 : 0)} KiB`
      : `${value} B`;

function byteAt(address: number): number | null {
  const index = address - props.windowStart;
  const value = props.bytes[index];
  return value === undefined ? null : value;
}
function selected(address: number): boolean {
  const range = props.selection;
  return !!range && address >= range.start && address < range.end;
}

interface Row {
  address: number;
  top: number;
  cells: Array<{ address: number; text: string; ascii: string }>;
}

const rows = computed<Row[]>(() => {
  const list: Row[] = [];
  /* When the canvas height is capped, scrollTop is a compressed coordinate.
   * Visible rows must still be spaced by the real rowHeight or they stack on
   * top of each other (which is what a 128 MiB buffer used to look like). */
  const rowOffset = logicalScrollTop.value - firstRow.value * rowHeight.value;
  const baseTop = scrollTop.value - rowOffset;
  for (let offset = 0; offset < visibleRowCount.value; offset += 1) {
    const row = firstRow.value + offset;
    const address = row * columnCount.value;
    const cells = [];
    for (let column = 0; column < columnCount.value; column += 1) {
      const current = address + column;
      if (current >= props.total) break;
      const value = byteAt(current);
      cells.push({
        address: current,
        text: value === null ? "··" : hex2(value),
        ascii:
          value === null
            ? " "
            : value >= 0x20 && value < 0x7f
              ? String.fromCharCode(value)
              : ".",
      });
    }
    list.push({
      address,
      top: baseTop + offset * rowHeight.value,
      cells,
    });
  }
  return list;
});

const columns = computed(() =>
  Array.from({ length: columnCount.value }, (_, index) => index),
);
const gridStyle = computed(() => ({
  "--hex-columns": String(columnCount.value),
  "--hex-row-height": `${rowHeight.value}px`,
  "--hex-font-size": `${props.fontSize}px`,
}));

const originLabel = computed(() =>
  props.buffer?.origin === "device" ? t("hex.origin.device") : t("hex.origin.file"),
);
const selectionLabel = computed(() => {
  const range = props.selection;
  if (!range)
    return caret.value === null
      ? ""
      : t("hex.status.offset", { address: hex8(caret.value) });
  const length = range.end - range.start;
  return tn("hex.status.selected", length, {
    start: hex8(range.start),
    end: hex8(range.end - 1),
    size: size(length),
  });
});

/* Ask the parent for whatever the viewport now covers, plus overscan so that
 * small scrolls do not trigger a round trip. */
let requestTimer: number | undefined;
let lastRequest = { start: -1, length: -1 };
function requestWindow(immediate = false) {
  const start = Math.max(0, (firstRow.value - OVERSCAN_ROWS) * columnCount.value);
  const length = Math.min(
    props.total - start,
    (visibleRowCount.value + OVERSCAN_ROWS * 2) * columnCount.value,
  );
  if (length <= 0) return;
  /* At the end of a large buffer, sub-pixel scroll noise used to emit a new
   * window every frame and flash ·· placeholders while the file was re-read. */
  if (start === lastRequest.start && length === lastRequest.length) return;
  window.clearTimeout(requestTimer);
  const emitRequest = () => {
    lastRequest = { start, length };
    emit("requestWindow", start, length);
  };
  if (immediate) return emitRequest();
  requestTimer = window.setTimeout(emitRequest, 60);
}

function onScroll() {
  const next = scroller.value?.scrollTop ?? 0;
  if (next === scrollTop.value) return;
  scrollTop.value = next;
  requestWindow();
}

function scrollToAddress(address: number, center = true) {
  if (!scroller.value) return;
  const row = Math.floor(address / columnCount.value);
  const logical = center
    ? Math.max(0, row * rowHeight.value - viewportHeight.value / 2)
    : row * rowHeight.value;
  scroller.value.scrollTop = scrollTopFromLogical(logical);
  scrollTop.value = scroller.value.scrollTop;
  lastRequest = { start: -1, length: -1 };
  requestWindow(true);
}

function setSelection(from: number, to: number) {
  const start = Math.max(0, Math.min(from, to));
  const end = Math.min(props.total, Math.max(from, to) + 1);
  emit("updateSelection", { start, end });
}

function onCellDown(event: MouseEvent, address: number) {
  if (event.button === 2) {
    if (!selected(address)) {
      caret.value = address;
      anchor.value = address;
      setSelection(address, address);
    }
    return;
  }
  event.preventDefault();
  nibble.value = null;
  caret.value = address;
  scroller.value?.focus();
  if (event.shiftKey && anchor.value !== null) setSelection(anchor.value, address);
  else {
    anchor.value = address;
    setSelection(address, address);
  }
}
function onCellEnter(event: MouseEvent, address: number) {
  if (event.buttons !== 1 || anchor.value === null) return;
  caret.value = address;
  setSelection(anchor.value, address);
}

function moveCaret(delta: number, extend: boolean) {
  const current = caret.value ?? props.selection?.start ?? 0;
  const next = Math.max(0, Math.min(props.total - 1, current + delta));
  caret.value = next;
  nibble.value = null;
  if (extend && anchor.value !== null) setSelection(anchor.value, next);
  else {
    anchor.value = next;
    setSelection(next, next);
  }
  const row = Math.floor(next / columnCount.value);
  const logicalTop = row * rowHeight.value;
  const element = scroller.value;
  if (!element) return;
  const viewTop = logicalScrollTop.value;
  const viewBottom = viewTop + viewportHeight.value;
  if (logicalTop < viewTop) element.scrollTop = scrollTopFromLogical(logicalTop);
  else if (logicalTop + rowHeight.value > viewBottom)
    element.scrollTop = scrollTopFromLogical(
      logicalTop + rowHeight.value - viewportHeight.value,
    );
  scrollTop.value = element.scrollTop;
  requestWindow();
}

function onKeydown(event: KeyboardEvent) {
  const perPage = Math.max(1, Math.floor(viewportHeight.value / rowHeight.value));
  switch (event.key) {
    case "ArrowLeft":
      event.preventDefault();
      return moveCaret(-1, event.shiftKey);
    case "ArrowRight":
      event.preventDefault();
      return moveCaret(1, event.shiftKey);
    case "ArrowUp":
      event.preventDefault();
      return moveCaret(-columnCount.value, event.shiftKey);
    case "ArrowDown":
      event.preventDefault();
      return moveCaret(columnCount.value, event.shiftKey);
    case "PageUp":
      event.preventDefault();
      return moveCaret(-perPage * columnCount.value, event.shiftKey);
    case "PageDown":
      event.preventDefault();
      return moveCaret(perPage * columnCount.value, event.shiftKey);
    case "Home":
      event.preventDefault();
      scrollToAddress(0, false);
      return moveCaret(-(caret.value ?? 0), event.shiftKey);
    case "End":
      event.preventDefault();
      scrollToAddress(props.total - 1, false);
      caret.value = props.total - 1;
      return;
  }
  if (event.ctrlKey && event.key.toLowerCase() === "a") {
    event.preventDefault();
    emit("updateSelection", { start: 0, end: props.total });
    return;
  }
  if (event.ctrlKey || event.altKey || event.metaKey) return;
  /* Typing hex digits overwrites the buffer one nibble at a time. */
  if (!props.editable) return;
  const digit = Number.parseInt(event.key, 16);
  if (event.key.length !== 1 || Number.isNaN(digit)) return;
  event.preventDefault();
  const address = caret.value ?? props.selection?.start ?? 0;
  if (nibble.value && nibble.value.address === address) {
    emit("edit", address, [(nibble.value.high << 4) | digit]);
    nibble.value = null;
    moveCaret(1, false);
  } else nibble.value = { address, high: digit };
}

function onContextMenu(event: MouseEvent) {
  event.preventDefault();
  emit("contextMenu", event.clientX, event.clientY);
}

let observer: ResizeObserver | undefined;
onMounted(() => {
  if (!scroller.value) return;
  observer = new ResizeObserver(() => {
    viewportHeight.value = scroller.value?.clientHeight ?? 400;
    viewportWidth.value = scroller.value?.clientWidth ?? 900;
    requestWindow();
  });
  observer.observe(scroller.value);
  viewportHeight.value = scroller.value.clientHeight;
  viewportWidth.value = scroller.value.clientWidth;
  requestWindow(true);
});
onBeforeUnmount(() => {
  observer?.disconnect();
  window.clearTimeout(requestTimer);
});

watch(
  () => [props.total, columnCount.value, props.buffer?.path],
  () => {
    lastRequest = { start: -1, length: -1 };
    requestWindow(true);
  },
);

defineExpose({ scrollToAddress });
</script>

<template>
  <section class="hex-buffer" :style="gridStyle">
    <div class="hex-main">
      <header class="buffer-head">
        <Icon icon="mdi:file-document-outline" />
        <strong class="buffer-name">{{ buffer?.fileName ?? $t("hex.noBuffer") }}</strong>
        <span
          v-if="buffer"
          class="muted-text buffer-meta"
          :title="`CRC32 ${buffer.crc32}`"
          >{{ size(buffer.size) }} · {{ originLabel }}</span
        >
        <button v-else type="button" class="link-button" @click="emit('openBuffer')">
          {{ $t("hex.openImage") }}
        </button>
      </header>

      <div class="hex-head" :class="{ 'no-ascii': !showAscii }">
        <span class="addr-cell">{{ $t("common.address") }}</span>
        <span
          v-for="column in columns"
          :key="column"
          class="byte-cell"
          :class="{ pad: column % 8 === 0 && column > 0 }"
          >{{ hex2(column).slice(-2) }}</span
        >
        <span v-if="showAscii" class="ascii-head">ASCII</span>
      </div>

      <div
        ref="scroller"
        class="hex-scroll"
        tabindex="0"
        @scroll.passive="onScroll"
        @keydown="onKeydown"
        @contextmenu="onContextMenu"
      >
        <p v-if="!total" class="hex-placeholder">
          {{ $t("hex.placeholder.buffer") }}
        </p>
        <div v-else class="hex-canvas" :style="{ height: `${canvasHeight}px` }">
          <div
            v-for="row in rows"
            :key="row.address"
            class="hex-row"
            :class="{ 'no-ascii': !showAscii }"
            :style="{ transform: `translateY(${row.top}px)` }"
          >
            <span class="addr-cell">{{ hex8(row.address) }}</span>
            <span
              v-for="cell in row.cells"
              :key="cell.address"
              class="byte-cell"
              :class="{
                pad:
                  (cell.address - row.address) % 8 === 0 && cell.address !== row.address,
                sel: selected(cell.address),
                caret: caret === cell.address,
                editing: nibble?.address === cell.address,
              }"
              @mousedown="onCellDown($event, cell.address)"
              @mouseenter="onCellEnter($event, cell.address)"
              >{{
                nibble?.address === cell.address
                  ? `${nibble.high.toString(16).toUpperCase()}_`
                  : cell.text
              }}</span
            >
            <span v-if="showAscii" class="ascii-cells">
              <i
                v-for="cell in row.cells"
                :key="`a-${cell.address}`"
                :class="{ sel: selected(cell.address) }"
                @mousedown="onCellDown($event, cell.address)"
                @mouseenter="onCellEnter($event, cell.address)"
                >{{ cell.ascii }}</i
              >
            </span>
          </div>
        </div>
        <div v-if="loading" class="hex-loading">
          <Icon icon="mdi:loading" />{{ $t("hex.loading") }}
        </div>
        <p v-if="total && !hasData && !loading" class="hex-placeholder overlay">
          {{ $t("hex.placeholder.noWindow") }}
        </p>
      </div>

      <footer class="hex-status">
        <span>{{ selectionLabel || $t("hex.status.noSelection") }}</span>
        <span class="status-spacer"></span>
        <span v-if="raw && chip" class="muted-text">{{
          $t("hex.status.rawPage", { page: chip.page_size, oob: chip.oob_size })
        }}</span>
        <span class="muted-text">{{
          bytesPerRow === "auto"
            ? $t("hex.status.bytesPerRowAuto", { count: columnCount })
            : $t("hex.status.bytesPerRow", { count: columnCount })
        }}</span>
        <span class="muted-text">{{
          $t("hex.status.addressable", { size: size(total) })
        }}</span>
      </footer>
    </div>

    <BufferConfigBar
      :device="device"
      :options="options"
      :is-nand="isNand"
      :busy="busy"
      :max-clock-mhz="maxClockMhz"
      @update-options="emit('updateOptions', $event)"
    />
  </section>
</template>
