<script setup lang="ts">
import { computed, ref } from "vue";
import { Icon } from "@iconify/vue";
import ModalShell from "./ModalShell.vue";
import type { ChipSummary, FlashKind } from "../types";

const props = defineProps<{ chips: ChipSummary[] }>();
const emit = defineEmits<{ select: [chip: ChipSummary]; close: [] }>();

const LIMIT = 400;
const search = ref("");
const kind = ref<"all" | FlashKind>("all");
const support = ref<"all" | "programmable" | "id-only">("programmable");
const selected = ref<ChipSummary | null>(null);

const matches = computed(() =>
  props.chips.filter((chip) => {
    const query = search.value.trim().toUpperCase();
    return (
      (!query ||
        chip.name.includes(query) ||
        chip.manufacturer.toUpperCase().includes(query) ||
        chip.jedec_id.replace(/\s/g, "").includes(query.replace(/\s/g, ""))) &&
      (kind.value === "all" || chip.kind === kind.value) &&
      (support.value === "all" ||
        (support.value === "programmable" ? chip.programmable : !chip.programmable))
    );
  }),
);
const rows = computed(() => matches.value.slice(0, LIMIT));

function accept() {
  if (selected.value?.programmable) emit("select", selected.value);
}
/* Arrow keys move through the result list without leaving the search box. */
function onSearchKeydown(event: KeyboardEvent) {
  if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
  event.preventDefault();
  const list = rows.value;
  if (!list.length) return;
  const index = list.findIndex(
    (chip) => chip.name === selected.value?.name && chip.kind === selected.value?.kind,
  );
  const next =
    event.key === "ArrowDown"
      ? Math.min(list.length - 1, index + 1)
      : Math.max(0, index - 1);
  selected.value = list[next];
  document
    .querySelector(".finder-table tr.selected")
    ?.scrollIntoView({ block: "nearest" });
}
</script>

<template>
  <ModalShell
    :title="$t('dialog.finder.title')"
    :subtitle="$tn('dialog.finder.subtitle', chips.length)"
    icon="mdi:database-search"
    dialog-class="finder-dialog"
    @close="emit('close')"
    @submit="accept"
  >
    <div class="filter-bar">
      <label class="search-box"
        ><Icon icon="mdi:magnify" /><input
          v-model="search"
          data-autofocus
          spellcheck="false"
          :placeholder="$t('dialog.finder.searchPlaceholder')"
          @keydown="onSearchKeydown" /></label
      ><label class="stack-field"
        >{{ $t("dialog.finder.filter.kind")
        }}<select v-model="kind">
          <option value="all">{{ $t("dialog.kind.all") }}</option>
          <option value="nor">{{ $t("dialog.kind.nor") }}</option>
          <option value="nand">{{ $t("dialog.kind.nand") }}</option>
        </select></label
      ><label class="stack-field"
        >{{ $t("dialog.finder.filter.support")
        }}<select v-model="support">
          <option value="programmable">
            {{ $t("dialog.finder.support.programmable") }}
          </option>
          <option value="id-only">{{ $t("dialog.finder.support.idOnly") }}</option>
          <option value="all">{{ $t("dialog.finder.support.all") }}</option>
        </select></label
      ><span class="result-count"
        >{{ $tn("dialog.finder.results", matches.length)
        }}{{
          matches.length > LIMIT
            ? ` ${$t("dialog.finder.limited", { count: LIMIT })}`
            : ""
        }}</span
      >
    </div>

    <div class="finder-table">
      <table>
        <thead>
          <tr>
            <th>{{ $t("dialog.finder.column.model") }}</th>
            <th>{{ $t("dialog.finder.column.manufacturer") }}</th>
            <th>{{ $t("dialog.finder.column.type") }}</th>
            <th>{{ $t("dialog.finder.column.jedec") }}</th>
            <th>{{ $t("dialog.finder.column.voltage") }}</th>
            <th>{{ $t("dialog.finder.column.capacity") }}</th>
            <th>{{ $t("dialog.finder.column.page") }}</th>
            <th>{{ $t("dialog.finder.column.block") }}</th>
            <th>{{ $t("dialog.finder.column.support") }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-if="!rows.length">
            <td colspan="9" class="empty-row">
              {{ $t("dialog.finder.empty") }}
            </td>
          </tr>
          <tr
            v-for="chip in rows"
            :key="`${chip.kind}-${chip.name}`"
            :class="{
              muted: !chip.programmable,
              selected: selected?.name === chip.name && selected?.kind === chip.kind,
            }"
            @click="selected = chip"
            @dblclick="chip.programmable && emit('select', chip)"
          >
            <td>
              <strong>{{ chip.name }}</strong
              ><small v-if="!chip.programmable"
                >&nbsp;{{ $t("dialog.finder.idOnly") }}</small
              >
            </td>
            <td>{{ chip.manufacturer.toUpperCase() }}</td>
            <td>{{ chip.kind_label }}</td>
            <td class="mono">{{ chip.jedec_id }}</td>
            <td>{{ chip.voltage_label }}</td>
            <td>{{ chip.capacity_label }}</td>
            <td>{{ chip.page_size }} B</td>
            <td>
              {{
                chip.block_size >= 1024
                  ? `${chip.block_size / 1024} KiB`
                  : `${chip.block_size} B`
              }}
            </td>
            <td>
              {{
                chip.programmable
                  ? chip.operation_support || $t("dialog.finder.standardSpi")
                  : chip.support_reason
              }}
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <template #actions>
      <span class="dialog-hint muted-text">{{ $t("dialog.finder.doubleClick") }}</span>
      <span class="dialog-spacer"></span>
      <button type="button" class="secondary-button" @click="emit('close')">
        {{ $t("common.cancel") }}</button
      ><button
        type="button"
        class="primary-button"
        :disabled="!selected?.programmable"
        @click="accept"
      >
        {{ $t("dialog.finder.useSelected") }}
      </button>
    </template>
  </ModalShell>
</template>
