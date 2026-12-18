<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { Trash2 } from "lucide-vue-next";
import type { WebsiteDomainEntry } from "@/types/api";
import { DOMAIN_HINT_LINES, domainKey, parseDomainInput } from "../siteModify";
import { useSiteSettingsContext } from "../useSiteSettings";

const { settings, pendingAction, addDomains, removeDomains } = useSiteSettingsContext();

const domainInput = ref("");
const selectedKeys = ref<Set<string>>(new Set());
const localErrors = ref<string[]>([]);

const domains = computed<WebsiteDomainEntry[]>(() => settings.value?.domains ?? []);
const hintPlaceholder = DOMAIN_HINT_LINES.join("\n");

const selectedDomains = computed(() =>
  domains.value.filter((d) => selectedKeys.value.has(domainKey(d))),
);
const selectableCount = computed(
  () => domains.value.filter((d) => d.operable !== false && !d.primary).length,
);
const allSelected = computed(
  () =>
    selectableCount.value > 0 &&
    domains.value
      .filter((d) => d.operable !== false && !d.primary)
      .every((d) => selectedKeys.value.has(domainKey(d))),
);

watch(domains, () => {
  const valid = new Set(domains.value.map(domainKey));
  selectedKeys.value = new Set([...selectedKeys.value].filter((k) => valid.has(k)));
});

function isInoperable(entry: WebsiteDomainEntry): boolean {
  return entry.primary === true || entry.operable === false;
}

function toggleRow(entry: WebsiteDomainEntry): void {
  if (isInoperable(entry)) return;
  const next = new Set(selectedKeys.value);
  const key = domainKey(entry);
  if (next.has(key)) next.delete(key);
  else next.add(key);
  selectedKeys.value = next;
}

function toggleAll(): void {
  if (allSelected.value) {
    selectedKeys.value = new Set();
    return;
  }
  selectedKeys.value = new Set(
    domains.value.filter((d) => !isInoperable(d)).map((d) => domainKey(d)),
  );
}

async function handleAdd(): Promise<void> {
  localErrors.value = [];
  const parsed = parseDomainInput(domainInput.value, domains.value);
  if (parsed.errors.length > 0) {
    localErrors.value = parsed.errors;
    return;
  }
  if (parsed.entries.length === 0) {
    localErrors.value = ["Enter at least one domain, one per line."];
    return;
  }
  const ok = await addDomains(parsed.entries);
  if (ok) {
    domainInput.value = "";
    selectedKeys.value = new Set();
  }
}

async function handleDeleteSelected(): Promise<void> {
  localErrors.value = [];
  if (selectedDomains.value.length === 0) return;
  const ok = await removeDomains(selectedDomains.value);
  if (ok) selectedKeys.value = new Set();
}

async function handleDeleteOne(entry: WebsiteDomainEntry): Promise<void> {
  if (isInoperable(entry)) return;
  localErrors.value = [];
  await removeDomains([entry]);
}
</script>

<template>
  <div class="ru-site-pane">
    <h3 class="ru-site-pane__title">Domain Manager</h3>

    <div class="ru-site-field">
      <label class="ru-site-label" for="site-domain-input">Domain list</label>
      <textarea
        id="site-domain-input"
        v-model="domainInput"
        class="ru-input ru-site-textarea"
        rows="5"
        :placeholder="hintPlaceholder"
        :disabled="pendingAction !== null"
      />
      <ul class="ru-site-hints">
        <li v-for="line in DOMAIN_HINT_LINES" :key="line">{{ line }}</li>
      </ul>
    </div>

    <div class="ru-site-actions">
      <button
        type="button"
        class="ru-btn ru-btn--primary"
        :disabled="pendingAction !== null"
        @click="handleAdd"
      >
        {{ pendingAction?.startsWith("Add domain") ? "Adding..." : "Add" }}
      </button>
    </div>

    <div v-if="localErrors.length > 0" class="ru-alert" role="alert">
      <div>
        <strong>Fix these entries before adding:</strong>
        <ul class="ru-site-hints ru-site-hints--error">
          <li v-for="err in localErrors" :key="err">{{ err }}</li>
        </ul>
      </div>
    </div>

    <div class="ru-table-wrap">
      <table class="ru-table ru-site-table">
        <thead>
          <tr>
            <th class="ru-site-checkcol">
              <input
                type="checkbox"
                :checked="allSelected"
                :disabled="selectableCount === 0 || pendingAction !== null"
                aria-label="Select all removable domains"
                @change="toggleAll"
              />
            </th>
            <th>Domain name</th>
            <th>Port</th>
            <th>Operate</th>
          </tr>
        </thead>
        <tbody>
          <tr v-if="domains.length === 0">
            <td colspan="4" class="ru-site-empty">No Data</td>
          </tr>
          <tr v-for="entry in domains" v-else :key="domainKey(entry)">
            <td class="ru-site-checkcol">
              <input
                type="checkbox"
                :checked="selectedKeys.has(domainKey(entry))"
                :disabled="isInoperable(entry) || pendingAction !== null"
                :aria-label="`Select ${entry.domain}`"
                @change="toggleRow(entry)"
              />
            </td>
            <td>
              <span class="ru-mono">{{ entry.domain }}</span>
              <span v-if="entry.primary" class="ru-badge ru-site-badge">Primary</span>
            </td>
            <td class="ru-mono">{{ entry.port }}</td>
            <td>
              <span v-if="isInoperable(entry)" class="ru-site-muted">Inoperable</span>
              <button
                v-else
                type="button"
                class="ru-btn ru-btn--secondary ru-site-btn-sm"
                :disabled="pendingAction !== null"
                @click="handleDeleteOne(entry)"
              >
                <Trash2 :size="13" aria-hidden="true" /> Delete
              </button>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <div class="ru-site-actions">
      <button
        type="button"
        class="ru-btn ru-btn--secondary"
        :disabled="selectedDomains.length === 0 || pendingAction !== null"
        @click="handleDeleteSelected"
      >
        <Trash2 :size="14" aria-hidden="true" />
        Delete Selected{{ selectedDomains.length ? ` (${selectedDomains.length})` : "" }}
      </button>
    </div>
  </div>
</template>
