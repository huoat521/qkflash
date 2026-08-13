<script setup lang="ts">
import { nextTick, ref, watch } from "vue";
import { Icon } from "@iconify/vue";
import { resolveLogText } from "../logText";
import type { LogEntry } from "../types";

const props = defineProps<{
  entries: LogEntry[];
  summary: string;
  hasResult: boolean;
  collapsed: boolean;
  outcome: "success" | "failed" | "cancelled" | null;
}>();
const emit = defineEmits<{
  clear: [];
  saveReport: [];
  exportLog: [];
  toggleCollapsed: [];
}>();

const logBody = ref<HTMLElement | null>(null);
const autoScroll = ref(true);

function onLogScroll() {
  const element = logBody.value;
  if (!element) return;
  autoScroll.value =
    element.scrollTop + element.clientHeight >= element.scrollHeight - 24;
}

watch(
  () => props.entries.length,
  async () => {
    if (!autoScroll.value || props.collapsed) return;
    await nextTick();
    if (logBody.value) logBody.value.scrollTop = logBody.value.scrollHeight;
  },
);
</script>

<template>
  <section class="activity-pane" :class="{ collapsed }">
    <header class="activity-head">
      <strong class="activity-title">{{ $t("activity.tab.log") }}</strong>
      <span
        v-if="summary"
        class="activity-summary"
        :class="outcome ?? undefined"
        :title="summary"
        >{{ summary }}</span
      >
      <span class="status-spacer"></span>
      <button
        v-if="hasResult"
        type="button"
        class="link-button"
        :title="$t('activity.tip.saveReport')"
        @click="emit('saveReport')"
      >
        <Icon icon="mdi:file-download-outline" />{{
          $t("activity.action.report")
        }}
      </button>
      <button
        v-if="!collapsed"
        type="button"
        class="link-button"
        :title="$t('activity.tip.exportLog')"
        :disabled="!entries.length"
        @click="emit('exportLog')"
      >
        <Icon icon="mdi:export" />{{ $t("activity.action.export") }}
      </button>
      <button
        v-if="!collapsed"
        type="button"
        class="link-button"
        :title="$t('activity.tip.clearLog')"
        :disabled="!entries.length"
        @click="emit('clear')"
      >
        <Icon icon="mdi:trash-can-outline" />{{ $t("activity.action.clear") }}
      </button>
      <button
        type="button"
        class="icon-button"
        :title="
          collapsed ? $t('activity.tip.expand') : $t('activity.tip.collapse')
        "
        @click="emit('toggleCollapsed')"
      >
        <Icon :icon="collapsed ? 'mdi:chevron-up' : 'mdi:chevron-down'" />
      </button>
    </header>

    <div
      v-if="!collapsed"
      ref="logBody"
      class="log-console"
      @scroll.passive="onLogScroll"
    >
      <p v-if="!entries.length" class="pane-placeholder">
        {{ $t("activity.placeholder.emptyLog") }}
      </p>
      <div
        v-for="entry in entries"
        :key="entry.id"
        class="log-line"
        :class="entry.level.toLowerCase()"
      >
        <span class="log-time">{{ entry.time }}</span>
        <span v-if="entry.stage" class="log-stage">{{
          resolveLogText(entry.stage)
        }}</span>
        <span class="log-text">{{ resolveLogText(entry.message) }}</span>
      </div>
    </div>
  </section>
</template>
