<script setup lang="ts">
import { computed, ref } from "vue";
import { Icon } from "@iconify/vue";
import { projectDisplayName } from "../projectName";
import type {
  ChipSummary,
  ImageInfo,
  Partition,
  ProjectSettings,
  ProjectState,
  ValidationIssue,
} from "../types";

const props = defineProps<{
  project: ProjectState;
  chips: ChipSummary[];
  chip: ChipSummary | null;
  issues: ValidationIssue[];
  busy: boolean;
  imageEnd: number;
}>();
const emit = defineEmits<{
  newProject: [];
  open: [];
  save: [];
  saveAs: [];
  selectChip: [model: string];
  addImage: [];
  removeImage: [id: string];
  moveImage: [id: string, direction: -1 | 1];
  updateImage: [
    id: string,
    field: keyof ImageInfo,
    value: string | number | boolean,
  ];
  addPartition: [];
  removePartition: [id: string];
  updatePartition: [id: string, field: keyof Partition, value: string | number];
  updateSettings: [changes: Partial<ProjectSettings>];
  updateAction: [action: keyof ProjectState["actions"], value: boolean];
  alignImages: [kind: "page" | "block"];
  validate: [];
  run: [];
}>();

const tab = ref<"images" | "layout" | "settings">("images");
const title = computed(() => projectDisplayName(props.project));

/**
 * Stable, unbounded palette: golden-angle steps around the hue wheel so
 * consecutive images stay visually distinct even with dozens of mirrors.
 * Starts near the app accent blue.
 */
const imageColor = (index: number) => {
  const hue = (205 + index * 137.508) % 360;
  return `hsl(${hue.toFixed(1)} 58% 42%)`;
};

const isNand = computed(() => props.chip?.kind === "nand");
const canAlignPage = computed(() => (props.chip?.page_size ?? 0) > 1);
const canAlignBlock = computed(() => (props.chip?.block_size ?? 0) > 1);
const blockCount = computed(() =>
  props.chip?.block_size
    ? Math.floor(props.chip.total_size / props.chip.block_size)
    : 0,
);
const models = computed(() =>
  props.chips
    .filter((chip) => chip.programmable)
    .map((chip) => chip.name)
    .sort(),
);
const errors = computed(() =>
  props.issues.filter((issue) => issue.severity === "error"),
);
const usage = computed(() => {
  if (!props.chip?.total_size) return 0;
  return Math.min(100, (props.imageEnd * 100) / props.chip.total_size);
});
/* Proportional bar of where each enabled image lands in the address space. */
const layout = computed(() =>
  props.project.images
    .map((image, index) => ({ image, index }))
    .filter(({ image }) => image.enabled && image.length > 0)
    .map(({ image, index }) => ({
      id: image.id,
      name: image.fileName,
      color: imageColor(index),
      offset: image.flashOffset,
      left: props.chip?.total_size
        ? (image.flashOffset * 100) / props.chip.total_size
        : 0,
      width: props.chip?.total_size
        ? Math.max(0.4, (image.length * 100) / props.chip.total_size)
        : 0,
    })),
);

const hex = (value: number) =>
  `0x${value.toString(16).toUpperCase().padStart(8, "0")}`;
const size = (value: number) =>
  value >= 1048576
    ? `${(value / 1048576).toFixed(value % 1048576 ? 2 : 0)} MiB`
    : value >= 1024
      ? `${(value / 1024).toFixed(value % 1024 ? 1 : 0)} KiB`
      : `${value} B`;
const parse = (value: string) => {
  const text = value.trim();
  const parsed = /^0x/i.test(text)
    ? Number.parseInt(text.slice(2), 16)
    : Number.parseInt(text, 10);
  return Number.isNaN(parsed) ? 0 : Math.max(0, parsed);
};
</script>

<template>
  <main class="project-view">
    <header class="project-chrome">
      <div class="view-title">
        <Icon icon="mdi:view-list" />
        <div>
          <strong
            >{{ title
            }}<span
              v-if="project.dirty"
              class="dirty-dot"
              :title="$t('project.unsavedChanges')"
            ></span
          ></strong>
          <small class="muted-text">{{
            project.path || $t("project.notSaved")
          }}</small>
        </div>
      </div>

      <label class="project-target"
        ><span>{{ $t("project.target") }}</span>
        <select
          :value="project.chipModel"
          :disabled="busy"
          @change="
            emit('selectChip', ($event.target as HTMLSelectElement).value)
          "
        >
          <option value="">{{ $t("project.selectChip") }}</option>
          <option v-for="model in models" :key="model" :value="model">
            {{ model }}
          </option>
        </select></label
      >

      <div class="heading-actions">
        <button
          type="button"
          class="ghost-button"
          :disabled="busy"
          :title="$t('project.new')"
          @click="emit('newProject')"
        >
          <Icon icon="mdi:file-plus" /><span>{{ $t("project.new") }}</span>
        </button>
        <button
          type="button"
          class="ghost-button"
          :disabled="busy"
          :title="$t('project.open')"
          @click="emit('open')"
        >
          <Icon icon="mdi:folder-open" /><span>{{ $t("project.open") }}</span>
        </button>
        <button
          type="button"
          class="ghost-button"
          :disabled="busy || !project.dirty"
          :title="$t('common.save')"
          @click="emit('save')"
        >
          <Icon icon="mdi:content-save" /><span>{{ $t("common.save") }}</span>
        </button>
        <button
          type="button"
          class="ghost-button"
          :disabled="busy"
          @click="emit('saveAs')"
        >
          {{ $t("project.saveAs") }}
        </button>
      </div>
    </header>

    <nav class="project-tabs" role="tablist">
      <button
        v-for="item in [
          { id: 'images', label: $t('project.images') },
          { id: 'layout', label: $t('project.layout') },
          { id: 'settings', label: $t('project.settings') },
        ]"
        :key="item.id"
        type="button"
        role="tab"
        :aria-selected="tab === item.id"
        :class="{ active: tab === item.id }"
        @click="tab = item.id as typeof tab"
      >
        {{ item.label }}
      </button>
    </nav>

    <div class="view-scroll project-body">
      <template v-if="tab === 'images'">
        <section class="project-section grow">
          <div class="section-toolbar">
            <span class="muted-text">{{
              $t("project.imagesEnabled", {
                enabled: project.images.filter((image) => image.enabled).length,
                total: project.images.length,
              })
            }}</span>
            <div class="section-toolbar-actions">
              <button
                type="button"
                class="ghost-button"
                :disabled="busy || !canAlignPage"
                :title="
                  canAlignPage
                    ? $t('project.align.pageTip', {
                        align: hex(chip?.page_size ?? 0),
                      })
                    : $t('project.align.unavailable')
                "
                @click="emit('alignImages', 'page')"
              >
                <Icon icon="mdi:arrow-collapse-horizontal" />{{
                  $t("project.align.page")
                }}
              </button>
              <button
                type="button"
                class="ghost-button"
                :disabled="busy || !canAlignBlock"
                :title="
                  canAlignBlock
                    ? $t('project.align.blockTip', {
                        align: hex(chip?.block_size ?? 0),
                      })
                    : $t('project.align.unavailable')
                "
                @click="emit('alignImages', 'block')"
              >
                <Icon icon="mdi:view-grid-plus-outline" />{{
                  $t("project.align.block")
                }}
              </button>
              <button
                type="button"
                class="secondary-button"
                :disabled="busy"
                @click="emit('addImage')"
              >
                <Icon icon="mdi:plus" />{{ $t("project.addImage") }}
              </button>
            </div>
          </div>

          <table class="grid-table image-table">
            <thead>
              <tr>
                <th class="tight">{{ $t("project.columnOn") }}</th>
                <th>{{ $t("common.file") }}</th>
                <th>{{ $t("project.columnFileOffset") }}</th>
                <th>{{ $t("project.columnFlashOffset") }}</th>
                <th>{{ $t("common.length") }}</th>
                <th>{{ $t("project.columnFill") }}</th>
                <th class="tight" colspan="3"></th>
              </tr>
            </thead>
            <tbody>
              <tr v-if="!project.images.length">
                <td colspan="9" class="empty-row">
                  {{ $t("project.noImages") }}
                </td>
              </tr>
              <tr v-for="(image, index) in project.images" :key="image.id">
                <td class="tight">
                  <input
                    type="checkbox"
                    :checked="image.enabled"
                    @change="
                      emit(
                        'updateImage',
                        image.id,
                        'enabled',
                        ($event.target as HTMLInputElement).checked,
                      )
                    "
                  />
                </td>
                <td :title="image.path">
                  <div class="image-file">
                    <i
                      class="image-swatch"
                      :style="{ background: imageColor(index) }"
                      aria-hidden="true"
                    ></i>
                    <div class="image-file-meta">
                      <strong>{{ image.fileName }}</strong>
                      <small class="muted-text"
                        >{{ size(image.size) }} · CRC32
                        {{ image.crc32 }}</small
                      >
                    </div>
                  </div>
                </td>
                <td>
                  <input
                    class="mono"
                    :value="hex(image.fileOffset)"
                    @change="
                      emit(
                        'updateImage',
                        image.id,
                        'fileOffset',
                        parse(($event.target as HTMLInputElement).value),
                      )
                    "
                  />
                </td>
                <td>
                  <input
                    class="mono"
                    :value="hex(image.flashOffset)"
                    @change="
                      emit(
                        'updateImage',
                        image.id,
                        'flashOffset',
                        parse(($event.target as HTMLInputElement).value),
                      )
                    "
                  />
                </td>
                <td>
                  <input
                    class="mono"
                    :value="image.length"
                    @change="
                      emit(
                        'updateImage',
                        image.id,
                        'length',
                        parse(($event.target as HTMLInputElement).value),
                      )
                    "
                  />
                </td>
                <td>
                  <input
                    class="mono tiny"
                    maxlength="2"
                    :value="
                      image.fill.toString(16).toUpperCase().padStart(2, '0')
                    "
                    @change="
                      emit(
                        'updateImage',
                        image.id,
                        'fill',
                        Number.parseInt(
                          ($event.target as HTMLInputElement).value,
                          16,
                        ) || 0,
                      )
                    "
                  />
                </td>
                <td class="tight">
                  <button
                    type="button"
                    class="icon-button"
                    :title="$t('project.moveUp')"
                    :disabled="!index"
                    @click="emit('moveImage', image.id, -1)"
                  >
                    <Icon icon="mdi:chevron-up" />
                  </button>
                </td>
                <td class="tight">
                  <button
                    type="button"
                    class="icon-button"
                    :title="$t('project.moveDown')"
                    :disabled="index === project.images.length - 1"
                    @click="emit('moveImage', image.id, 1)"
                  >
                    <Icon icon="mdi:chevron-down" />
                  </button>
                </td>
                <td class="tight">
                  <button
                    type="button"
                    class="icon-button danger"
                    :title="$t('project.removeImage')"
                    @click="emit('removeImage', image.id)"
                  >
                    <Icon icon="mdi:trash-can-outline" />
                  </button>
                </td>
              </tr>
            </tbody>
          </table>

          <div class="section-strip">
            <span class="strip-label">{{ $t("project.actions") }}</span>
            <div class="action-row">
              <label class="check-row" :title="$t('project.preflightAlways')"
                ><input type="checkbox" checked disabled />{{
                  $t("project.preflight")
                }}</label
              >
              <label class="check-row"
                ><input
                  type="checkbox"
                  :checked="project.actions.erase"
                  @change="
                    emit(
                      'updateAction',
                      'erase',
                      ($event.target as HTMLInputElement).checked,
                    )
                  "
                />{{ $t("project.actionErase") }}</label
              >
              <label
                class="check-row"
                :title="$t('project.actionEraseWholeChipTip')"
                ><input
                  type="checkbox"
                  :checked="project.actions.eraseWholeChip"
                  :disabled="!project.actions.erase"
                  @change="
                    emit(
                      'updateAction',
                      'eraseWholeChip',
                      ($event.target as HTMLInputElement).checked,
                    )
                  "
                />{{ $t("project.actionEraseWholeChip") }}</label
              >
              <label
                v-for="action in [
                  ['blankCheck', $t('project.actionBlankCheck')],
                  ['program', $t('project.actionProgram')],
                  ['verify', $t('project.actionVerify')],
                ]"
                :key="action[0]"
                class="check-row"
                ><input
                  type="checkbox"
                  :checked="
                    project.actions[action[0] as keyof ProjectState['actions']]
                  "
                  @change="
                    emit(
                      'updateAction',
                      action[0] as keyof ProjectState['actions'],
                      ($event.target as HTMLInputElement).checked,
                    )
                  "
                />{{ action[1] }}</label
              >
            </div>
          </div>
        </section>
      </template>

      <template v-else-if="tab === 'layout'">
        <section class="project-section">
          <div class="section-toolbar">
            <h3>{{ $t("project.flashMap") }}</h3>
            <span class="muted-text">{{
              $t("project.mapSummary", {
                end: hex(imageEnd),
                capacity: chip?.capacity_label ?? $t("project.unknownCapacity"),
                used: usage.toFixed(1),
              })
            }}</span>
          </div>
          <div class="section-pad">
            <div class="flash-map">
              <div
                v-for="span in layout"
                :key="span.id"
                class="flash-span"
                :style="{
                  left: `${span.left}%`,
                  width: `${span.width}%`,
                  background: span.color,
                }"
                :title="`${span.name} · ${hex(span.offset)}`"
              ></div>
            </div>
            <div class="flash-scale">
              <span>0x00000000</span><span class="status-spacer"></span
              ><span>{{ hex(chip?.total_size ?? 0) }}</span>
            </div>
            <div v-if="layout.length" class="map-legend">
              <span v-for="span in layout" :key="span.id" :title="span.name">
                <i class="swatch" :style="{ background: span.color }"></i>
                {{ span.name }}
              </span>
            </div>
            <p v-if="!layout.length" class="field-hint">
              {{ $t("project.mapHint") }}
            </p>
          </div>
        </section>

        <section class="project-section grow" :class="{ inactive: !isNand }">
          <div class="section-toolbar">
            <h3>{{ $t("project.partitions") }}</h3>
            <span class="muted-text">{{ $t("project.partitionsNote") }}</span>
            <div class="section-toolbar-actions">
              <button
                type="button"
                class="secondary-button"
                :disabled="busy || !isNand"
                @click="emit('addPartition')"
              >
                <Icon icon="mdi:plus" />{{ $t("project.addPartition") }}
              </button>
            </div>
          </div>
          <p v-if="!isNand" class="field-hint section-pad">
            {{ $t("project.partitionsNandOnly") }}
          </p>
          <table v-else class="grid-table">
            <thead>
              <tr>
                <th>{{ $t("common.name") }}</th>
                <th>{{ $t("project.columnStartBlock") }}</th>
                <th>{{ $t("project.columnLastBlock") }}</th>
                <th>{{ $t("project.columnUsedBlocks") }}</th>
                <th>{{ $t("project.columnImageOffset") }}</th>
                <th class="tight"></th>
              </tr>
            </thead>
            <tbody>
              <tr v-if="!project.partitions.length">
                <td colspan="6" class="empty-row">
                  {{ $t("project.noPartitions") }}
                </td>
              </tr>
              <tr v-for="partition in project.partitions" :key="partition.id">
                <td>
                  <input
                    :value="partition.name"
                    @change="
                      emit(
                        'updatePartition',
                        partition.id,
                        'name',
                        ($event.target as HTMLInputElement).value,
                      )
                    "
                  />
                </td>
                <td>
                  <input
                    class="mono"
                    type="number"
                    min="0"
                    :max="blockCount"
                    :value="partition.startBlock"
                    @change="
                      emit(
                        'updatePartition',
                        partition.id,
                        'startBlock',
                        parse(($event.target as HTMLInputElement).value),
                      )
                    "
                  />
                </td>
                <td>
                  <input
                    class="mono"
                    type="number"
                    min="0"
                    :max="blockCount"
                    :value="partition.lastBlock"
                    @change="
                      emit(
                        'updatePartition',
                        partition.id,
                        'lastBlock',
                        parse(($event.target as HTMLInputElement).value),
                      )
                    "
                  />
                </td>
                <td>
                  <input
                    class="mono"
                    type="number"
                    min="0"
                    :value="partition.usedBlocks"
                    @change="
                      emit(
                        'updatePartition',
                        partition.id,
                        'usedBlocks',
                        parse(($event.target as HTMLInputElement).value),
                      )
                    "
                  />
                </td>
                <td>
                  <input
                    class="mono"
                    :value="hex(partition.imageOffset)"
                    @change="
                      emit(
                        'updatePartition',
                        partition.id,
                        'imageOffset',
                        parse(($event.target as HTMLInputElement).value),
                      )
                    "
                  />
                </td>
                <td class="tight">
                  <button
                    type="button"
                    class="icon-button danger"
                    :title="$t('project.removePartition')"
                    @click="emit('removePartition', partition.id)"
                  >
                    <Icon icon="mdi:trash-can-outline" />
                  </button>
                </td>
              </tr>
            </tbody>
          </table>
        </section>
      </template>

      <template v-else>
        <section class="project-section">
          <div class="section-toolbar">
            <h3>{{ $t("project.bus") }}</h3>
          </div>
          <div class="options-grid three section-pad">
            <label class="stack-field"
              >{{ $t("project.maxClock") }}
              <input
                type="number"
                min="1000"
                step="1000"
                :value="project.settings.maxFrequencyKhz"
                @change="
                  emit('updateSettings', {
                    maxFrequencyKhz: parse(
                      ($event.target as HTMLInputElement).value,
                    ),
                  })
                "
            /></label>
            <label class="stack-field"
              >{{ $t("project.minClock") }}
              <input
                type="number"
                min="100"
                step="500"
                :value="project.settings.minFrequencyKhz"
                @change="
                  emit('updateSettings', {
                    minFrequencyKhz: parse(
                      ($event.target as HTMLInputElement).value,
                    ),
                  })
                "
            /></label>
            <label class="stack-field"
              >{{ $t("project.preferredWidth") }}
              <select
                :value="String(project.settings.preferredWidth)"
                @change="
                  emit('updateSettings', {
                    preferredWidth: Number(
                      ($event.target as HTMLSelectElement).value,
                    ),
                  })
                "
              >
                <option value="1">{{ $t("project.width1") }}</option>
                <option value="2">{{ $t("project.width2") }}</option>
                <option value="4">{{ $t("project.width4") }}</option>
              </select></label
            >
            <label class="stack-field"
              >{{ $t("project.spiMode") }}
              <select
                :value="String(project.settings.spiMode)"
                @change="
                  emit('updateSettings', {
                    spiMode: Number(($event.target as HTMLSelectElement).value),
                  })
                "
              >
                <option value="0">{{ $t("project.spiMode0") }}</option>
                <option value="3">{{ $t("project.spiMode3") }}</option>
              </select></label
            >
            <label class="stack-field"
              >{{ $t("project.stabilityReads") }}
              <input
                type="number"
                min="1"
                max="8"
                :value="project.settings.stabilityReads"
                @change="
                  emit('updateSettings', {
                    stabilityReads: parse(
                      ($event.target as HTMLInputElement).value,
                    ),
                  })
                "
            /></label>
            <div class="check-column">
              <label class="check-row"
                ><input
                  type="checkbox"
                  :checked="project.settings.adaptive"
                  @change="
                    emit('updateSettings', {
                      adaptive: ($event.target as HTMLInputElement).checked,
                    })
                  "
                />{{ $t("project.adaptiveClock") }}</label
              >
              <label class="check-row"
                ><input
                  type="checkbox"
                  :checked="project.settings.requireIdMatch"
                  @change="
                    emit('updateSettings', {
                      requireIdMatch: ($event.target as HTMLInputElement)
                        .checked,
                    })
                  "
                />{{ $t("project.requireIdMatch") }}</label
              >
            </div>
          </div>
        </section>

        <section class="project-section" :class="{ inactive: !isNand }">
          <div class="section-toolbar">
            <h3>{{ $t("project.nandPolicy") }}</h3>
          </div>
          <p v-if="!isNand" class="field-hint section-pad">
            {{ $t("project.nandPolicyHint") }}
          </p>
          <div class="options-grid three section-pad">
            <label class="stack-field"
              >{{ $t("project.dataLayout") }}
              <select
                :value="project.settings.dataLayout"
                @change="
                  emit('updateSettings', {
                    dataLayout: ($event.target as HTMLSelectElement).value as
                      'main' | 'main+oob',
                  })
                "
              >
                <option value="main">{{ $t("project.layoutMain") }}</option>
                <option value="main+oob">
                  {{ $t("project.layoutMainOob") }}
                </option>
              </select></label
            >
            <label class="stack-field"
              >{{ $t("project.badBlockPolicy") }}
              <select
                :value="project.settings.badBlockPolicy"
                @change="
                  emit('updateSettings', {
                    badBlockPolicy: ($event.target as HTMLSelectElement)
                      .value as ProjectSettings['badBlockPolicy'],
                  })
                "
              >
                <option value="stop">{{ $t("project.policyStop") }}</option>
                <option value="skip-globally">
                  {{ $t("project.policySkipGlobally") }}
                </option>
                <option value="partition-skip">
                  {{ $t("project.policyPartitionSkip") }}
                </option>
              </select></label
            >
            <label class="stack-field"
              >{{ $t("project.verifyFrame") }}
              <input
                type="number"
                min="64"
                step="64"
                :value="project.settings.verifyFrameBytes"
                @change="
                  emit('updateSettings', {
                    verifyFrameBytes: parse(
                      ($event.target as HTMLInputElement).value,
                    ),
                  })
                "
            /></label>
            <label class="stack-field"
              >{{ $t("project.maxBitErrors") }}
              <input
                type="number"
                min="0"
                max="16"
                :value="project.settings.maxBitErrors"
                @change="
                  emit('updateSettings', {
                    maxBitErrors: parse(
                      ($event.target as HTMLInputElement).value,
                    ),
                  })
                "
            /></label>
            <div class="check-column">
              <label class="check-row"
                ><input
                  type="checkbox"
                  :checked="project.settings.internalEcc"
                  @change="
                    emit('updateSettings', {
                      internalEcc: ($event.target as HTMLInputElement).checked,
                    })
                  "
                />{{ $t("project.internalEcc") }}</label
              >
              <label class="check-row"
                ><input
                  type="checkbox"
                  :checked="project.settings.skipBlankPages"
                  @change="
                    emit('updateSettings', {
                      skipBlankPages: ($event.target as HTMLInputElement)
                        .checked,
                    })
                  "
                />{{ $t("project.skipBlankPages") }}</label
              >
              <label class="check-row"
                ><input
                  type="checkbox"
                  :checked="project.settings.compareOob"
                  @change="
                    emit('updateSettings', {
                      compareOob: ($event.target as HTMLInputElement).checked,
                    })
                  "
                />{{ $t("project.compareOob") }}</label
              >
            </div>
          </div>
        </section>
      </template>
    </div>

    <footer class="project-footer">
      <ul v-if="issues.length" class="issue-list compact">
        <li
          v-for="issue in issues"
          :key="issue.field + issue.message"
          :class="issue.severity"
        >
          <Icon
            :icon="
              issue.severity === 'error' ? 'mdi:alert-circle' : 'mdi:alert'
            "
          />{{ issue.message }}
        </li>
      </ul>
      <div class="view-footer">
        <span class="muted-text">{{
          errors.length
            ? $tn("project.blockingIssues", errors.length)
            : $t("project.readyToRun")
        }}</span>
        <span class="status-spacer"></span>
        <button
          type="button"
          class="secondary-button"
          :disabled="busy"
          @click="emit('validate')"
        >
          <Icon icon="mdi:shield-check" />{{ $t("project.validate") }}
        </button>
        <button
          type="button"
          class="primary-button"
          :disabled="busy || !!errors.length"
          @click="emit('run')"
        >
          <Icon icon="mdi:play-circle" />{{ $t("project.run") }}
        </button>
      </div>
    </footer>
  </main>
</template>
