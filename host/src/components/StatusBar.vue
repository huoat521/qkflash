<script setup lang="ts">
import { computed } from "vue";
import { Icon } from "@iconify/vue";
import { t } from "../i18n";
import type { ChipSummary, DeviceSnapshot, OperationProgress } from "../types";

const props = defineProps<{
  status: string;
  tone: "idle" | "ready" | "busy" | "error" | "success";
  chip: ChipSummary | null;
  device: DeviceSnapshot;
  progress: OperationProgress;
  percent: number;
  outcome: "success" | "failed" | "cancelled" | null;
  busy: boolean;
  elapsedMs: number;
}>();

const duration = (milliseconds: number) => {
  const total = Math.max(0, Math.round(milliseconds / 1000));
  return `${String(Math.floor(total / 60)).padStart(2, "0")}:${String(total % 60).padStart(2, "0")}`;
};

const fillWidth = computed(() => Math.min(100, Math.max(0, props.percent)));
const progressTone = computed(() => {
  if (props.busy) return "busy";
  if (props.outcome === "success") return "success";
  if (props.outcome === "failed") return "failed";
  if (props.outcome === "cancelled") return "cancelled";
  return "idle";
});
const remaining = computed(() => {
  const completed = props.progress?.completed ?? 0;
  const total = props.progress?.total ?? 0;
  const rate = props.progress?.bytes_per_second ?? 0;
  if (!props.busy || !rate || !total || completed >= total) return "";
  return duration(((total - completed) / rate) * 1000);
});
const throughput = computed(() =>
  props.progress?.bytes_per_second
    ? `${(props.progress.bytes_per_second / 1048576).toFixed(1)} MiB/s`
    : "—",
);
const busLabel = computed(() =>
  props.device.current_clock_khz
    ? `x${props.device.read_width} @ ${Math.round(props.device.current_clock_khz / 1000)} MHz`
    : t("shell.status.busIdle"),
);
</script>

<template>
  <footer class="status-bar" :class="progressTone">
    <span class="status-cell state" :class="tone" :title="status">
      <Icon
        :icon="
          tone === 'error'
            ? 'mdi:alert-circle'
            : tone === 'busy'
              ? 'mdi:loading'
              : tone === 'success' || tone === 'ready'
                ? 'mdi:check-circle'
                : 'mdi:information'
        "
        :class="{ spin: tone === 'busy' }"
      />
      <strong>{{ status }}</strong>
    </span>
    <span class="status-cell progress-cell">
      <div
        class="progress-track"
        role="progressbar"
        :aria-valuenow="fillWidth"
        aria-valuemin="0"
        aria-valuemax="100"
        :title="status"
      >
        <i
          class="progress-fill"
          :class="progressTone"
          :style="{ width: `${fillWidth}%` }"
        ></i>
      </div>
      <b class="mono progress-pct">{{ fillWidth }}%</b>
    </span>
    <span
      class="status-cell chip-cell grow"
      :title="chip?.name ?? $t('shell.status.noChip')"
    >
      <strong v-if="chip">{{ chip.name }}</strong>
      <template v-if="chip"> · {{ chip.capacity_label }}</template>
      <template v-else>{{ $t("shell.status.noChip") }}</template>
    </span>
    <span class="status-cell bus-cell" :title="$t('shell.status.busTip')">{{
      busLabel
    }}</span>
    <span
      class="status-cell mono metric-cell throughput-cell"
      :title="$t('shell.status.throughputTip')"
      >{{ busy || elapsedMs > 0 ? throughput : "—" }}</span
    >
    <span
      class="status-cell mono metric-cell elapsed-cell"
      :title="$t('shell.status.elapsedTip')"
      >{{ duration(elapsedMs) }}</span
    >
    <span
      class="status-cell mono metric-cell eta-cell"
      :title="$t('shell.status.etaTip')"
    >
      {{
        remaining ? $t("shell.status.eta", { value: remaining }) : "—"
      }}
    </span>
  </footer>
</template>
