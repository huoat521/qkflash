<script setup lang="ts">
import { computed, ref } from "vue";
import { Icon } from "@iconify/vue";
import { t } from "../i18n";
import type {
  BenchmarkLeg,
  ChipSummary,
  DeviceSnapshot,
  DiagnoseOutcome,
} from "../types";

const props = defineProps<{
  device: DeviceSnapshot;
  chip: ChipSummary | null;
  busy: boolean;
  usbBenchmark: boolean;
  benchmark: BenchmarkLeg[];
  diagnose: DiagnoseOutcome | null;
}>();
const emit = defineEmits<{
  runBenchmark: [
    request: {
      direction: "in" | "out" | "both";
      total: number;
      verify: boolean;
    },
  ];
  runDiagnose: [request: { length: number; reads: number }];
  scanBadBlocks: [];
}>();

const direction = ref<"in" | "out" | "both">("both");
const totalMib = ref(8);
const verifyPayload = ref(false);
const diagnoseKib = ref(256);
const diagnoseReads = ref(5);
const mapZoom = ref(1);

const isNand = computed(() => props.chip?.kind === "nand");
const blocks = computed(() =>
  isNand.value && props.chip?.block_size
    ? Math.floor(props.chip.total_size / props.chip.block_size)
    : 0,
);
const badSet = computed(() => new Set(props.device.bad_blocks));
const badRatio = computed(() =>
  blocks.value
    ? ((props.device.bad_blocks.length * 100) / blocks.value).toFixed(2)
    : "0.00",
);
const peak = computed(() =>
  Math.max(1, ...props.benchmark.map((leg) => leg.mibPerSecond)),
);
function blockLabel(index: number) {
  if (!props.chip) return t("tools.blockTipPlain", { index });
  const address = `0x${(index * props.chip.block_size).toString(16).toUpperCase().padStart(8, "0")}`;
  const key = badSet.value.has(index) ? "tools.blockTipBad" : "tools.blockTip";
  return t(key, { index, address });
}

/* Titles are built on hover so a busy-state re-render does not format
 * a tip string for every NAND block up front. */
function onBlockEnter(event: Event, index: number) {
  const target = event.currentTarget;
  if (!(target instanceof HTMLElement) || target.title) return;
  target.title = blockLabel(index);
}
</script>

<template>
  <main class="tools-view">
    <div class="view-scroll tools-grid">
      <section class="group-box">
        <header class="group-head">
          <h3>{{ $t("tools.usbThroughput") }}</h3>
          <span v-if="!usbBenchmark" class="badge warn">{{
            $t("tools.notAdvertised")
          }}</span>
        </header>
        <div class="tool-form">
          <label class="stack-field"
            >{{ $t("tools.direction")
            }}<select v-model="direction">
              <option value="both">{{ $t("tools.directionBoth") }}</option>
              <option value="in">{{ $t("tools.directionIn") }}</option>
              <option value="out">{{ $t("tools.directionOut") }}</option>
            </select></label
          >
          <label class="stack-field"
            >{{ $t("tools.sizeMib")
            }}<input v-model.number="totalMib" type="number" min="1" max="256"
          /></label>
          <label class="check-row"
            ><input v-model="verifyPayload" type="checkbox" />{{
              $t("tools.verifyPayload")
            }}</label
          >
          <button
            type="button"
            class="secondary-button"
            :disabled="busy || !usbBenchmark || !device.connected"
            :title="device.connected ? '' : $t('tools.connectFirst')"
            @click="
              emit('runBenchmark', {
                direction,
                total: totalMib * 1024 * 1024,
                verify: verifyPayload,
              })
            "
          >
            <Icon icon="mdi:speedometer" />{{ $t("tools.measure") }}
          </button>
        </div>
        <div v-if="benchmark.length" class="bar-chart">
          <div v-for="leg in benchmark" :key="leg.direction" class="bar-row">
            <span class="bar-label">{{
              leg.direction === "in" ? $t("tools.legIn") : $t("tools.legOut")
            }}</span>
            <span class="bar-track"
              ><i :style="{ width: `${(leg.mibPerSecond / peak) * 100}%` }"></i
            ></span>
            <span class="bar-value mono"
              >{{ leg.mibPerSecond.toFixed(2) }} MiB/s</span
            >
            <span class="bar-note muted-text mono"
              >{{ leg.seconds.toFixed(3) }} s</span
            >
          </div>
        </div>
        <p v-else class="field-hint">
          {{ $t("tools.benchmarkHint") }}
        </p>
      </section>

      <section class="group-box">
        <header class="group-head">
          <h3>{{ $t("tools.readStability") }}</h3>
          <span class="muted-text">{{ $t("tools.readStabilityNote") }}</span>
        </header>
        <div class="tool-form">
          <label class="stack-field"
            >{{ $t("tools.lengthKib")
            }}<input
              v-model.number="diagnoseKib"
              type="number"
              min="4"
              max="8192"
          /></label>
          <label class="stack-field"
            >{{ $t("tools.passes")
            }}<input
              v-model.number="diagnoseReads"
              type="number"
              min="1"
              max="10000"
          /></label>
          <button
            type="button"
            class="secondary-button"
            :disabled="busy || !chip || !device.connected"
            :title="chip ? '' : $t('tools.selectChipFirst')"
            @click="
              emit('runDiagnose', {
                length: diagnoseKib * 1024,
                reads: diagnoseReads,
              })
            "
          >
            <Icon icon="mdi:pulse" />{{ $t("common.run") }}
          </button>
        </div>
        <dl v-if="diagnose" class="panel-facts wide">
          <dt>{{ $t("tools.model") }}</dt>
          <dd>{{ diagnose.model }}</dd>
          <dt>JEDEC ID</dt>
          <dd class="mono">{{ diagnose.id }}</dd>
          <dt>{{ $t("tools.passes") }}</dt>
          <dd>{{ diagnose.passes }} × {{ diagnose.bytesPerPass }} B</dd>
          <dt>CRC32</dt>
          <dd class="mono">{{ diagnose.crc32 }}</dd>
          <dt>{{ $t("tools.throughput") }}</dt>
          <dd>
            {{
              $t("tools.throughputValue", {
                speed: diagnose.mibPerSecond.toFixed(2),
                clock: Math.round(diagnose.clockKhz / 1000),
              })
            }}
          </dd>
        </dl>
        <p v-else class="field-hint">
          {{ $t("tools.diagnoseHint") }}
        </p>
      </section>

      <section class="group-box wide-card">
        <header class="group-head">
          <h3>{{ $t("tools.badBlocks") }}</h3>
          <span v-if="isNand" class="muted-text">{{
            $t("tools.badBlockSummary", {
              bad: device.bad_blocks.length,
              total: blocks,
              ratio: badRatio,
            })
          }}</span>
          <label v-if="isNand" class="stack-field inline-zoom"
            >{{ $t("tools.zoom")
            }}<select v-model.number="mapZoom">
              <option :value="1">{{ $t("tools.zoomSmall") }}</option>
              <option :value="2">{{ $t("tools.zoomMedium") }}</option>
              <option :value="3">{{ $t("tools.zoomLarge") }}</option>
            </select></label
          >
          <button
            type="button"
            class="secondary-button"
            :disabled="busy || !isNand || !device.connected"
            @click="emit('scanBadBlocks')"
          >
            <Icon icon="mdi:scanner" />{{ $t("common.scan") }}
          </button>
        </header>
        <p v-if="!isNand" class="field-hint">
          {{ $t("tools.badBlocksNandOnly") }}
        </p>
        <template v-else>
          <div
            class="block-map"
            :style="{ '--block-size': `${mapZoom * 6}px` }"
            role="img"
            :aria-label="
              $t('tools.badBlockMapLabel', {
                bad: device.bad_blocks.length,
                total: blocks,
              })
            "
            v-memo="[blocks, device.bad_blocks, mapZoom]"
          >
            <i
              v-for="block in blocks"
              :key="block"
              :class="{ bad: badSet.has(block - 1) }"
              @mouseenter="onBlockEnter($event, block - 1)"
            ></i>
          </div>
          <div class="map-legend">
            <span><i class="swatch good"></i>{{ $t("tools.legendGood") }}</span>
            <span><i class="swatch bad"></i>{{ $t("tools.legendBad") }}</span>
            <span v-if="device.bad_blocks.length" class="mono muted-text"
              >{{
                $t("tools.blockList", {
                  list: device.bad_blocks.slice(0, 16).join(", "),
                })
              }}{{ device.bad_blocks.length > 16 ? " …" : "" }}</span
            >
          </div>
        </template>
      </section>
    </div>
  </main>
</template>
