<script setup lang="ts">
import { computed, reactive } from "vue";
import { Icon } from "@iconify/vue";
import ModalShell from "./ModalShell.vue";
import type { PipelineOptions } from "../types";

const props = defineProps<{
  options: PipelineOptions;
  defaults: PipelineOptions;
  isNand: boolean;
  skipBlankSupported: boolean;
  maxClockKhz: number;
}>();
const emit = defineEmits<{ save: [options: PipelineOptions]; cancel: [] }>();

const draft = reactive<PipelineOptions>({ ...props.options });

const clocks = computed(() =>
  [72000, 54000, 43200, 36000, 27000, 21600, 18000, 9000, 4000, 1000].filter(
    (value) => !props.maxClockKhz || value <= props.maxClockKhz,
  ),
);
const changed = computed(() =>
  (Object.keys(draft) as Array<keyof PipelineOptions>).filter(
    (key) => draft[key] !== props.options[key],
  ),
);
const label = (khz: number) =>
  khz >= 1000 ? `${(khz / 1000).toFixed(khz % 1000 ? 1 : 0)} MHz` : `${khz} kHz`;

function restore() {
  Object.assign(draft, props.defaults);
}
</script>

<template>
  <ModalShell
    :title="$t('dialog.options.title')"
    :subtitle="$t('dialog.options.subtitle')"
    icon="mdi:tune-variant"
    dialog-class="options-dialog"
    @close="emit('cancel')"
    @submit="emit('save', { ...draft })"
  >
    <fieldset>
      <legend>{{ $t("dialog.options.legend.bus") }}</legend>
      <div class="options-grid">
        <label class="stack-field"
          >{{ $t("dialog.options.maxClock")
          }}<select v-model.number="draft.maximumClockKhz" data-autofocus>
            <option v-for="khz in clocks" :key="khz" :value="khz">
              {{ label(khz) }}
            </option>
          </select></label
        >
        <label class="stack-field"
          >{{ $t("dialog.options.busWidth")
          }}<select v-model.number="draft.preferredWidth">
            <option :value="4">{{ $t("dialog.options.width.x4") }}</option>
            <option :value="2">{{ $t("dialog.options.width.x2") }}</option>
            <option :value="1">{{ $t("dialog.options.width.x1") }}</option>
          </select></label
        >
        <label class="stack-field"
          >{{ $t("dialog.options.stabilityReads") }}
          <input v-model.number="draft.stabilityReads" type="number" min="1" max="8" />
        </label>
        <label class="stack-field"
          >{{ $t("dialog.options.voltageTolerance") }}
          <input
            v-model.number="draft.voltageToleranceMv"
            type="number"
            min="50"
            max="500"
            step="10"
        /></label>
        <label class="check-row"
          ><input v-model="draft.adaptive" type="checkbox" />{{
            $t("dialog.options.adaptive")
          }}</label
        >
        <label class="check-row"
          ><input v-model="draft.requireIdMatch" type="checkbox" />{{
            $t("dialog.options.requireIdMatch")
          }}</label
        >
      </div>
      <p class="field-hint">
        {{ $tn("dialog.options.hint.adaptive", draft.stabilityReads) }}
      </p>
    </fieldset>

    <fieldset>
      <legend>{{ $t("dialog.options.legend.pipeline") }}</legend>
      <div class="options-grid">
        <label class="check-row"
          ><input v-model="draft.eraseBeforeProgram" type="checkbox" />{{
            $t("dialog.options.eraseBeforeProgram")
          }}</label
        >
        <label class="check-row"
          ><input
            v-model="draft.eraseWholeChip"
            type="checkbox"
            :disabled="!draft.eraseBeforeProgram"
          />{{ $t("dialog.options.eraseWholeChip") }}</label
        >
        <label class="check-row"
          ><input
            v-model="draft.blankCheckAfterErase"
            type="checkbox"
            :disabled="!draft.eraseBeforeProgram"
          />{{ $t("dialog.options.blankCheckAfterErase") }}</label
        >
        <label class="check-row"
          ><input v-model="draft.verifyAfterProgram" type="checkbox" />{{
            $t("dialog.options.verifyAfterProgram")
          }}</label
        >
        <label class="check-row"
          ><input v-model="draft.releaseOnComplete" type="checkbox" />{{
            $t("dialog.options.releaseOnComplete")
          }}</label
        >
        <label
          class="check-row"
          :title="
            skipBlankSupported
              ? $t('dialog.options.skipBlank.supported')
              : $t('dialog.options.skipBlank.unsupported')
          "
          ><input
            v-model="draft.skipBlankPages"
            type="checkbox"
            :disabled="!skipBlankSupported"
          />{{ $t("dialog.options.skipBlankPages") }}</label
        >
      </div>
    </fieldset>

    <fieldset :disabled="!isNand" :class="{ inactive: !isNand }">
      <legend>NAND</legend>
      <div class="options-grid">
        <label class="stack-field"
          >{{ $t("dialog.options.badBlockPolicy")
          }}<select v-model="draft.badBlockPolicy">
            <option value="stop">{{ $t("dialog.options.policy.stop") }}</option>
            <option value="skip-globally">
              {{ $t("dialog.options.policy.skipGlobally") }}
            </option>
            <option value="partition-skip">
              {{ $t("dialog.options.policy.partitionSkip") }}
            </option>
            <option value="physical">
              {{ $t("dialog.options.policy.physical") }}
            </option>
          </select></label
        >
        <label class="check-row"
          ><input v-model="draft.raw" type="checkbox" />{{
            $t("dialog.options.raw")
          }}</label
        >
        <label class="check-row"
          ><input v-model="draft.internalEcc" type="checkbox" :disabled="draft.raw" />{{
            $t("dialog.options.internalEcc")
          }}</label
        >
      </div>
      <p v-if="!isNand" class="field-hint">
        {{ $t("dialog.options.hint.norOnly") }}
      </p>
      <p v-else-if="draft.raw" class="field-hint warn">
        {{ $t("dialog.options.hint.raw") }}
      </p>
    </fieldset>

    <template #actions>
      <button type="button" class="link-button" @click="restore">
        <Icon icon="mdi:restore" />{{ $t("common.restoreDefaults") }}
      </button>
      <span class="dialog-hint muted-text">{{
        changed.length
          ? $t("dialog.options.changed", { count: changed.length })
          : $t("dialog.options.noChanges")
      }}</span>
      <span class="dialog-spacer"></span>
      <button type="button" class="secondary-button" @click="emit('cancel')">
        {{ $t("common.cancel") }}</button
      ><button type="button" class="primary-button" @click="emit('save', { ...draft })">
        {{ $t("common.apply") }}
      </button>
    </template>
  </ModalShell>
</template>
