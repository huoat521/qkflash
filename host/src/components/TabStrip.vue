<script setup lang="ts">
import { Icon } from "@iconify/vue";
import { icons } from "../icons";
import type { View } from "../types";

defineProps<{ view: View; projectDirty: boolean }>();
const emit = defineEmits<{ navigate: [view: View] }>();

/* Labels stay as keys so they resolve at render time and follow a locale switch. */
const tabs = [
  {
    id: "programmer",
    icon: icons.tabProgrammer,
    labelKey: "shell.tab.programmer",
    accel: "Ctrl+1",
  },
  {
    id: "project",
    icon: icons.tabProject,
    labelKey: "shell.tab.project",
    accel: "Ctrl+2",
  },
  {
    id: "tools",
    icon: icons.tabTools,
    labelKey: "shell.tab.tools",
    accel: "Ctrl+3",
  },
] as const;
</script>

<template>
  <div class="tab-strip" role="tablist" :aria-label="$t('shell.tab.workspace')">
    <button
      v-for="tab in tabs"
      :key="tab.id"
      type="button"
      role="tab"
      :aria-selected="view === tab.id"
      :class="{ active: view === tab.id }"
      :title="`${$t(tab.labelKey)} (${tab.accel})`"
      @click="emit('navigate', tab.id as View)"
    >
      <Icon :icon="tab.icon" />
      <span>{{ $t(tab.labelKey) }}</span>
      <i v-if="tab.id === 'project' && projectDirty" class="dirty-dot"></i>
    </button>
  </div>
</template>
