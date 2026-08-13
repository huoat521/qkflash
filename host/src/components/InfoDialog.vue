<script setup lang="ts">
import ModalShell from "./ModalShell.vue";

defineProps<{ title: string; kind: "about" | "help"; version: string }>();
const emit = defineEmits<{ close: [] }>();
</script>

<template>
  <ModalShell
    :title="title"
    :icon="kind === 'about' ? 'mdi:memory' : 'mdi:book-open-page-variant'"
    :subtitle="
      kind === 'about' ? $t('dialog.info.subtitle.about') : $t('dialog.info.subtitle.help')
    "
    dialog-class="info-dialog"
    @close="emit('close')"
    @submit="emit('close')"
  >
    <dl v-if="kind === 'about'" class="panel-facts wide">
      <dt>{{ $t("dialog.info.fact.product") }}</dt>
      <dd>QKFlash {{ version }}</dd>
      <dt>{{ $t("dialog.info.fact.runtime") }}</dt>
      <dd>Tauri 2 · Vue 3</dd>
      <dt>{{ $t("dialog.info.fact.core") }}</dt>
      <dd>{{ $t("dialog.info.core") }}</dd>
      <dt>{{ $t("dialog.info.fact.families") }}</dt>
      <dd>{{ $t("dialog.info.families") }}</dd>
    </dl>

    <ol v-else class="help-steps">
      <li>
        <strong>{{ $t("dialog.info.step.target") }}</strong
        ><span>{{ $t("dialog.info.step.targetBody") }}</span>
      </li>
      <li>
        <strong>{{ $t("dialog.info.step.buffer") }}</strong
        ><span>{{ $t("dialog.info.step.bufferBody") }}</span>
      </li>
      <li>
        <strong>{{ $t("dialog.info.step.plan") }}</strong
        ><span>{{ $t("dialog.info.step.planBody") }}</span>
      </li>
      <li>
        <strong>{{ $t("dialog.info.step.run") }}</strong
        ><span>{{ $t("dialog.info.step.runBody") }}</span>
      </li>
      <li>
        <strong>{{ $t("dialog.info.step.project") }}</strong
        ><span>{{ $t("dialog.info.step.projectBody") }}</span>
      </li>
    </ol>

    <template #actions>
      <button type="button" class="primary-button" @click="emit('close')">
        {{ $t("common.close") }}
      </button>
    </template>
  </ModalShell>
</template>
