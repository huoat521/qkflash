<script setup lang="ts">
import { Icon } from "@iconify/vue";
import { t } from "../i18n";
import { icons } from "../icons";
import type { Operation } from "../types";

const props = defineProps<{
  operation: Operation;
  busy: boolean;
  connected: boolean;
  canOperate: boolean;
  hasBuffer: boolean;
  isProgrammerView: boolean;
}>();
const emit = defineEmits<{
  open: [];
  save: [];
  detect: [];
  find: [];
  auto: [];
  action: [operation: Operation];
  stop: [];
  options: [];
  connection: [];
}>();

/* Labels stay as keys so they resolve at render time and follow a locale switch. */
const operations = [
  {
    id: "auto",
    icon: icons.auto,
    labelKey: "shell.toolbar.auto",
    tipKey: "shell.toolbar.autoTip",
    tone: "go",
  },
  {
    id: "blank-check",
    icon: icons.blank,
    labelKey: "shell.toolbar.blank",
    tipKey: "shell.toolbar.blankTip",
  },
  {
    id: "erase",
    icon: icons.erase,
    labelKey: "shell.toolbar.erase",
    tipKey: "shell.toolbar.eraseTip",
    tone: "danger",
  },
  {
    id: "program",
    icon: icons.program,
    labelKey: "shell.toolbar.program",
    tipKey: "shell.toolbar.programTip",
    tone: "danger",
  },
  {
    id: "read",
    icon: icons.read,
    labelKey: "shell.toolbar.read",
    tipKey: "shell.toolbar.readTip",
  },
  {
    id: "verify",
    icon: icons.verify,
    labelKey: "shell.toolbar.verify",
    tipKey: "shell.toolbar.verifyTip",
  },
] as const;

type OperationId = (typeof operations)[number]["id"];

function trigger(id: OperationId) {
  if (id === "auto") emit("auto");
  else emit("action", id);
}
/* Program and verify are meaningless without a buffer, so the toolbar says so
 * instead of letting the run dialog fail later. */
function needsBuffer(id: OperationId) {
  return (id === "program" || id === "verify" || id === "auto") && !props.hasBuffer;
}
function disabled(id: OperationId) {
  return props.busy || !props.canOperate || needsBuffer(id);
}
function tip(item: (typeof operations)[number]) {
  if (needsBuffer(item.id)) return t("shell.toolbar.needsBuffer");
  if (!props.canOperate) return t("shell.toolbar.needsTarget");
  return t(item.tipKey);
}
</script>

<template>
  <div class="tool-bar">
    <div class="tool-group">
      <button
        type="button"
        class="tool-button"
        :disabled="busy"
        :title="$t('shell.toolbar.openTip')"
        @click="emit('open')"
      >
        <Icon :icon="icons.open" /><span>{{ $t("shell.toolbar.open") }}</span>
      </button>
      <button
        type="button"
        class="tool-button"
        :disabled="busy || !hasBuffer"
        :title="$t('shell.toolbar.saveTip')"
        @click="emit('save')"
      >
        <Icon :icon="icons.save" /><span>{{ $t("common.save") }}</span>
      </button>
    </div>

    <div class="tool-separator"></div>

    <div class="tool-group">
      <button
        type="button"
        class="tool-button"
        :disabled="busy"
        :title="$t('shell.toolbar.detectTip')"
        @click="emit('detect')"
      >
        <Icon :icon="icons.detect" /><span>{{ $t("shell.toolbar.detect") }}</span>
      </button>
      <button
        type="button"
        class="tool-button"
        :disabled="busy"
        :title="$t('shell.toolbar.findTip')"
        @click="emit('find')"
      >
        <Icon :icon="icons.findChip" /><span>{{ $t("shell.toolbar.find") }}</span>
      </button>
    </div>

    <div class="tool-separator"></div>

    <div class="tool-group">
      <button
        v-for="item in operations"
        :key="item.id"
        type="button"
        class="tool-button"
        :class="[
          'tone' in item ? item.tone : '',
          { selected: isProgrammerView && operation === item.id && !busy },
        ]"
        :disabled="disabled(item.id)"
        :title="tip(item)"
        @click="trigger(item.id)"
      >
        <Icon :icon="item.icon" /><span>{{ $t(item.labelKey) }}</span>
      </button>
    </div>

    <div class="tool-separator"></div>

    <button
      type="button"
      class="tool-button stop"
      :disabled="!busy"
      :title="$t('shell.toolbar.stopTip')"
      @click="emit('stop')"
    >
      <Icon :icon="icons.stop" /><span>{{ $t("common.stop") }}</span>
    </button>

    <div class="tool-spacer"></div>

    <div class="tool-group">
      <button
        type="button"
        class="tool-button"
        :disabled="busy"
        :title="$t('shell.toolbar.optionsTip')"
        @click="emit('options')"
      >
        <Icon :icon="icons.options" /><span>{{ $t("shell.toolbar.options") }}</span>
      </button>
      <button
        type="button"
        class="tool-button"
        :class="{ selected: connected }"
        :disabled="busy"
        :title="
          connected ? $t('shell.toolbar.disconnectTip') : $t('shell.toolbar.connectTip')
        "
        @click="emit('connection')"
      >
        <Icon :icon="connected ? icons.disconnect : icons.connect" /><span>{{
          connected ? $t("shell.toolbar.disconnect") : $t("shell.toolbar.connect")
        }}</span>
      </button>
    </div>
  </div>
</template>
