<script setup lang="ts">
import { Icon } from "@iconify/vue";
import ModalShell from "./ModalShell.vue";
import { LOCALES } from "../i18n";
import type { UserSettings } from "../types";

const settings = defineModel<UserSettings>({ required: true });
const emit = defineEmits<{ close: []; reset: [] }>();

/* Labels stay as keys so the buttons follow a language change. */
const themes = [
  {
    id: "light",
    icon: "mdi:white-balance-sunny",
    label: "dialog.settings.theme.light",
  },
  {
    id: "dark",
    icon: "mdi:moon-waning-crescent",
    label: "dialog.settings.theme.dark",
  },
  {
    id: "system",
    icon: "mdi:monitor",
    label: "dialog.settings.theme.system",
  },
] as const;
</script>

<template>
  <ModalShell
    :title="$t('dialog.settings.title')"
    :subtitle="$t('dialog.settings.subtitle')"
    icon="mdi:cog"
    dialog-class="settings-dialog"
    @close="emit('close')"
    @submit="emit('close')"
  >
    <fieldset>
      <legend>{{ $t("dialog.settings.legend.startup") }}</legend>
      <label class="check-row"
        ><input v-model="settings.autoConnect" type="checkbox" data-autofocus />{{
          $t("dialog.settings.autoConnect")
        }}</label
      >
      <label class="check-row"
        ><input v-model="settings.releaseOnDisconnect" type="checkbox" />{{
          $t("dialog.settings.releaseOnDisconnect")
        }}</label
      >
    </fieldset>

    <fieldset>
      <legend>{{ $t("dialog.settings.legend.safety") }}</legend>
      <label class="check-row"
        ><input v-model="settings.confirmDestructive" type="checkbox" />{{
          $t("dialog.settings.confirmDestructive")
        }}</label
      >
      <label class="check-row"
        ><input v-model="settings.rejectVoltageMismatch" type="checkbox" />{{
          $t("dialog.settings.rejectVoltageMismatch")
        }}</label
      >
      <label class="check-row"
        ><input v-model="settings.confirmExit" type="checkbox" />{{
          $t("dialog.settings.confirmExit")
        }}</label
      >
    </fieldset>

    <fieldset>
      <legend>{{ $t("dialog.settings.legend.hex") }}</legend>
      <div class="options-grid">
        <label class="stack-field"
          >{{ $t("dialog.settings.bytesPerRow")
          }}<select v-model="settings.bytesPerRow">
            <option value="auto">{{ $t("dialog.settings.bytesPerRow.auto") }}</option>
            <option :value="8">8</option>
            <option :value="16">16</option>
            <option :value="32">32</option>
            <option :value="64">64</option>
          </select></label
        >
        <label class="stack-field"
          >{{ $t("dialog.settings.fontSize") }}
          <select v-model.number="settings.hexFontSize">
            <option :value="12">12 px</option>
            <option :value="13">13 px</option>
            <option :value="14">14 px</option>
            <option :value="15">15 px</option>
            <option :value="16">16 px</option>
          </select></label
        >
        <label class="check-row"
          ><input v-model="settings.showAscii" type="checkbox" />{{
            $t("dialog.settings.showAscii")
          }}</label
        >
      </div>
    </fieldset>

    <fieldset>
      <legend>{{ $t("dialog.settings.legend.log") }}</legend>
      <label class="stack-field narrow"
        >{{ $t("dialog.settings.logLimit") }}
        <select v-model.number="settings.logLimit">
          <option :value="500">
            {{ $t("dialog.settings.entries", { count: 500 }) }}
          </option>
          <option :value="2000">
            {{ $t("dialog.settings.entries", { count: 2000 }) }}
          </option>
          <option :value="10000">
            {{ $t("dialog.settings.entries", { count: 10000 }) }}
          </option>
        </select></label
      >
    </fieldset>

    <fieldset>
      <legend>{{ $t("dialog.settings.legend.appearance") }}</legend>
      <div class="field-grid">
        <label class="stack-field"
          >{{ $t("dialog.settings.language") }}
          <select v-model="settings.language">
            <option v-for="option in LOCALES" :key="option.id" :value="option.id">
              {{ option.label }}
            </option>
          </select></label
        >
      </div>
      <div class="theme-options">
        <button
          v-for="theme in themes"
          :key="theme.id"
          type="button"
          :class="{ active: settings.theme === theme.id }"
          @click="settings.theme = theme.id"
        >
          <Icon :icon="theme.icon" />{{ $t(theme.label) }}
        </button>
      </div>
    </fieldset>

    <template #actions>
      <button type="button" class="link-button" @click="emit('reset')">
        <Icon icon="mdi:restore" />{{ $t("common.restoreDefaults") }}
      </button>
      <span class="dialog-spacer"></span>
      <button type="button" class="primary-button" @click="emit('close')">
        {{ $t("common.close") }}
      </button>
    </template>
  </ModalShell>
</template>
