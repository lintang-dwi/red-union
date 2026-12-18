<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { ShieldCheck } from "lucide-vue-next";
import { useSiteSettingsContext } from "../useSiteSettings";

const { site, settings, busy, pendingAction, saveSslEnabled, issueLetsEncrypt, renewSsl } =
  useSiteSettingsContext();

type SslTab = "current" | "business" | "letsencrypt" | "holder";

interface DomainOption {
  domain: string;
  port: number;
  primary: boolean;
  wildcard: boolean;
}

const activeTab = ref<SslTab>("current");
const email = ref("");
const selectedDomains = ref<string[]>([]);
const localError = ref<string | null>(null);

const ssl = computed(() => settings.value ?? null);
const primaryDomain = computed(() => {
  const domains = settings.value?.domains ?? [];
  const primary = domains.find((d) => d.primary);
  return primary?.domain ?? domains[0]?.domain ?? site.value.domain;
});

const sslEnabled = computed(() => Boolean(ssl.value?.ssl_enabled));
const rawStatus = computed(() => (ssl.value?.ssl_status ?? "").toLowerCase());
const certPresent = computed(() => {
  const s = ssl.value;
  if (!s) return false;
  return s.ssl_certificate_present ?? (Boolean(s.ssl_certificate_path) || s.ssl_enabled);
});

const statusKind = computed<"issued" | "pending" | "expired" | "disabled">(() => {
  const raw = rawStatus.value;
  if (raw === "issued" || raw === "pending" || raw === "expired") return raw;
  if (raw === "enabled") return "issued";
  if (raw === "disabled") return "disabled";
  if (sslEnabled.value) return "issued";
  return "disabled";
});

const statusLabel = computed(() => {
  switch (statusKind.value) {
    case "issued":
      return "Issued";
    case "pending":
      return "Pending";
    case "expired":
      return "Expired";
    default:
      return "Disabled";
  }
});

const statusBadgeClass = computed(() => {
  switch (statusKind.value) {
    case "issued":
      return "ru-badge--healthy";
    case "pending":
    case "expired":
      return "ru-badge--warning";
    default:
      return "";
  }
});

const coveredDomains = computed(() => ssl.value?.ssl_covered_domains ?? []);

const daysLeft = computed<number | null>(() => {
  const s = ssl.value;
  if (!s) return null;
  if (typeof s.ssl_days_remaining === "number") return s.ssl_days_remaining;
  if (s.ssl_not_after) {
    const ts = new Date(s.ssl_not_after).getTime();
    if (!Number.isNaN(ts)) return Math.floor((ts - Date.now()) / 86_400_000);
  }
  return null;
});

const canRenew = computed(() => {
  const s = ssl.value;
  if (!s) return false;
  if (s.ssl_renewable === true || s.ssl_certificate_present === true) return true;
  return rawStatus.value === "issued" || rawStatus.value === "expired";
});

const domainOptions = computed<DomainOption[]>(() => {
  const seen = new Set<string>();
  const options: DomainOption[] = [];
  for (const entry of settings.value?.domains ?? []) {
    const name = entry.domain.trim().toLowerCase();
    if (!name || seen.has(name)) continue;
    seen.add(name);
    options.push({
      domain: name,
      port: entry.port,
      primary: Boolean(entry.primary),
      wildcard: Boolean(entry.wildcard) || name.startsWith("*."),
    });
  }
  return options;
});

function defaultSelectedDomains(): string[] {
  const primary = domainOptions.value.find((o) => o.primary && !o.wildcard);
  if (primary) return [primary.domain];
  const first = domainOptions.value.find((o) => !o.wildcard);
  return first ? [first.domain] : [];
}

watch(
  domainOptions,
  (options) => {
    if (!email.value) email.value = `admin@${primaryDomain.value}`;
    const valid = new Set(options.filter((o) => !o.wildcard).map((o) => o.domain));
    const next = selectedDomains.value.filter((d) => valid.has(d));
    if (next.length === 0) {
      selectedDomains.value = defaultSelectedDomains();
    } else if (next.length !== selectedDomains.value.length) {
      selectedDomains.value = next;
    }
  },
  { immediate: true, deep: true },
);

watch(
  () => site.value.domain,
  () => {
    if (!email.value || email.value.startsWith("admin@")) {
      email.value = `admin@${primaryDomain.value}`;
    }
  },
);

const tabs = computed<Array<{ id: SslTab; label: string }>>(() => [
  {
    id: "current",
    label: `Current Certs - [${sslEnabled.value ? "Deployed" : "Not Deployed"}]`,
  },
  { id: "business", label: "Business certificate" },
  { id: "letsencrypt", label: "Let's Encrypt" },
  { id: "holder", label: "Certificate holder" },
]);

function formatDate(value: string | null | undefined): string {
  if (!value) return "-";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return date.toISOString().slice(0, 10);
}

function toggleDomain(option: DomainOption): void {
  if (option.wildcard) return;
  localError.value = null;
  const set = new Set(selectedDomains.value);
  if (set.has(option.domain)) set.delete(option.domain);
  else set.add(option.domain);
  selectedDomains.value = [...set];
}

async function handleDisableSsl(): Promise<void> {
  localError.value = null;
  await saveSslEnabled(false);
}

async function handleRenew(): Promise<void> {
  localError.value = null;
  await renewSsl();
}

async function handleIssue(): Promise<void> {
  localError.value = null;
  const value = email.value.trim();
  if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(value)) {
    localError.value = "Enter a valid email address for Let's Encrypt expiry notices.";
    return;
  }
  const domains = domainOptions.value
    .filter((o) => !o.wildcard && selectedDomains.value.includes(o.domain))
    .map((o) => o.domain);
  if (domains.length === 0) {
    localError.value = "Select at least one non-wildcard domain to issue a certificate.";
    return;
  }
  await issueLetsEncrypt(value, domains);
}
</script>

<template>
  <div class="ru-site-pane">
    <h3 class="ru-site-pane__title">SSL</h3>

    <div class="ru-site-tips" role="note">
      <ShieldCheck :size="16" aria-hidden="true" />
      <p>
        Free certificates are issued by Let's Encrypt through the control plane. HTTP-01 validation
        requires each domain's DNS to point to this server and port 80 to be reachable.
      </p>
    </div>

    <div class="ru-site-subtabs" role="tablist" aria-label="SSL sections">
      <button
        v-for="tab in tabs"
        :key="tab.id"
        type="button"
        role="tab"
        class="ru-site-subtab"
        :class="{ 'ru-site-subtab--active': activeTab === tab.id }"
        :aria-selected="activeTab === tab.id"
        @click="activeTab = tab.id"
      >
        {{ tab.label }}
      </button>
    </div>

    <div v-if="localError" class="ru-alert" role="alert">{{ localError }}</div>

    <template v-if="activeTab === 'current'">
      <div class="ru-site-card ru-ssl-status-card">
        <div class="ru-site-card__row">
          <div>
            <div class="ru-site-label">Certificate status</div>
            <span
              class="ru-badge ru-ssl-status"
              :class="statusBadgeClass"
              data-testid="ssl-status-badge"
            >
              <span class="ru-badge__dot" aria-hidden="true" />
              {{ statusLabel }}
            </span>
          </div>
          <div class="ru-site-actions">
            <button
              type="button"
              class="ru-btn ru-btn--primary"
              :disabled="busy || !canRenew"
              :title="canRenew ? 'Renew the certificate for this site' : 'No certificate available to renew'"
              @click="handleRenew"
            >
              {{ pendingAction === "Renew SSL" ? "Renewing..." : "Renew SSL" }}
            </button>
            <button
              v-if="sslEnabled"
              type="button"
              class="ru-btn ru-btn--secondary"
              :disabled="busy"
              @click="handleDisableSsl"
            >
              {{ pendingAction === "Disable SSL" ? "Disabling..." : "Disable SSL" }}
            </button>
          </div>
        </div>
      </div>

      <dl class="ru-site-kv">
        <dt>Certificate present</dt>
        <dd>{{ certPresent ? "Yes" : "No" }}</dd>
        <dt>Issuer</dt>
        <dd>{{ ssl?.ssl_issuer || "-" }}</dd>
        <dt>Valid from</dt>
        <dd class="ru-mono">{{ formatDate(ssl?.ssl_not_before) }}</dd>
        <dt>Valid until</dt>
        <dd class="ru-mono">
          {{ formatDate(ssl?.ssl_not_after) }}
          <span v-if="daysLeft !== null" class="ru-site-muted">
            ({{ daysLeft >= 0 ? `${daysLeft} day${daysLeft === 1 ? "" : "s"} remaining` : `expired ${Math.abs(daysLeft)} day${Math.abs(daysLeft) === 1 ? "" : "s"} ago` }})
          </span>
        </dd>
        <dt>Covered domains</dt>
        <dd>
          <template v-if="coveredDomains.length > 0">
            <span v-for="domain in coveredDomains" :key="domain" class="ru-mono ru-ssl-domain-chip">
              {{ domain }}
            </span>
          </template>
          <template v-else>-</template>
        </dd>
        <dt>Certificate path</dt>
        <dd class="ru-mono">{{ ssl?.ssl_certificate_path || "-" }}</dd>
        <dt>Key path</dt>
        <dd class="ru-mono">{{ ssl?.ssl_key_path || "-" }}</dd>
      </dl>
      <p v-if="ssl?.ssl_note" class="ru-site-hint" role="status">{{ ssl.ssl_note }}</p>
      <p v-if="statusKind === 'disabled'" class="ru-site-hint">
        TLS is currently disabled. Use the Let's Encrypt tab to issue a free certificate and enable SSL.
      </p>
      <p v-if="statusKind === 'expired'" class="ru-site-hint">
        The certificate has expired. Renew it to restore HTTPS for this site.
      </p>
    </template>

    <template v-else-if="activeTab === 'business'">
      <div class="ru-state-box ru-site-statebox">
        <p class="ru-state-box__title">Custom certificate upload is not available yet</p>
        <p class="ru-state-box__desc">
          Uploading a business PEM certificate and key requires a backend endpoint that is not available
          yet. Use the free Let's Encrypt tab to issue and renew certificates.
        </p>
      </div>
    </template>

    <template v-else-if="activeTab === 'letsencrypt'">
      <div class="ru-site-field">
        <span class="ru-site-label">Domains to include (SAN)</span>
        <div class="ru-ssl-domain-list">
          <label
            v-for="option in domainOptions"
            :key="option.domain"
            class="ru-site-check ru-ssl-domain-row"
            :class="{ 'ru-ssl-domain-row--disabled': option.wildcard }"
          >
            <input
              type="checkbox"
              :checked="!option.wildcard && selectedDomains.includes(option.domain)"
              :disabled="busy || option.wildcard"
              :aria-label="`Include domain ${option.domain}`"
              @change="toggleDomain(option)"
            />
            <span class="ru-mono">{{ option.domain }}</span>
            <span v-if="option.primary" class="ru-badge ru-site-badge">Primary</span>
            <span v-if="option.wildcard" class="ru-site-muted">
              Wildcard needs DNS-01 validation, which is not supported
            </span>
          </label>
          <p v-if="domainOptions.length === 0" class="ru-site-hint">No domains configured for this site.</p>
        </div>
        <p class="ru-site-hint">
          The primary domain is selected by default. Additional non-wildcard domains can be added to the
          same certificate.
        </p>
      </div>

      <div class="ru-site-field">
        <label class="ru-site-label" for="ssl-email">Email for expiry notices</label>
        <input
          id="ssl-email"
          v-model="email"
          type="email"
          class="ru-input"
          placeholder="admin@example.com"
          :disabled="busy"
        />
        <p class="ru-site-hint">Used for Let's Encrypt expiry notices.</p>
      </div>

      <div class="ru-site-actions">
        <button
          type="button"
          class="ru-btn ru-btn--primary"
          :disabled="busy"
          @click="handleIssue"
        >
          {{ pendingAction === "Apply Let's Encrypt" ? "Requesting..." : "Apply Let's Encrypt" }}
        </button>
      </div>

      <ul class="ru-site-hints">
        <li>HTTP-01 validation needs every selected domain's DNS pointing to this server and port 80 reachable from the internet.</li>
        <li>Issuance runs as a backend job; the certificate status in Current Certs refreshes after submission.</li>
        <li>Certificates auto-renew via the Renew SSL action (or scheduled renewal when configured on the backend).</li>
      </ul>
    </template>

    <template v-else>
      <p class="ru-site-hint">
        The certificate covers the domains listed below. Add domains from Domain Manager before issuing a
        multi-domain certificate.
      </p>
      <div class="ru-table-wrap">
        <table class="ru-table ru-site-table">
          <thead>
            <tr>
              <th>Domain name</th>
              <th>Port</th>
              <th>Holder</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="entry in settings?.domains ?? []" :key="`${entry.domain}:${entry.port}`">
              <td class="ru-mono">{{ entry.domain }}</td>
              <td class="ru-mono">{{ entry.port }}</td>
              <td class="ru-mono">{{ site.linux_user }}</td>
            </tr>
          </tbody>
        </table>
      </div>
    </template>
  </div>
</template>
