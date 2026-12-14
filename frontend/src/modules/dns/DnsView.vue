<script setup lang="ts">
import { onMounted, ref } from "vue";
import { controlPlaneApi } from "@/services/apiClient";
import { useFleetStore } from "@/stores/fleet";

interface DnsZone {
  id: string;
  node_id: string;
  zone: string;
  primary_ns: string;
  admin_email: string;
  ttl: number;
  sync_status: string;
}

interface DnsRecord {
  id: string;
  zone_id: string;
  name: string;
  record_type: string;
  value: string;
  ttl: number;
}

const fleet = useFleetStore();
const zones = ref<DnsZone[]>([]);
const selectedZone = ref<DnsZone | null>(null);
const records = ref<DnsRecord[]>([]);
const loading = ref(false);
const error = ref<string | null>(null);
const feedback = ref<string | null>(null);

const newZone = ref({ node_id: "", zone: "", primary_ns: "ns1.example.com.", admin_email: "admin.example.com.", ttl: 3600 });
const newRecord = ref({ name: "@", record_type: "A", value: "", ttl: 3600 });
const recordTypes = ["A", "AAAA", "CNAME", "MX", "TXT", "NS", "SRV", "CAA"];

async function loadZones(): Promise<void> {
  if (!fleet.authToken) {
    zones.value = [];
    return;
  }
  loading.value = true;
  error.value = null;
  try {
    const data = await controlPlaneApi.listDnsZones(fleet.authToken);
    zones.value = data.zones;
    if (!newZone.value.node_id && fleet.nodes.length > 0) {
      newZone.value.node_id = fleet.nodes[0].id;
    }
  } catch (err) {
    error.value = err instanceof Error ? err.message : "Failed to load DNS zones.";
  } finally {
    loading.value = false;
  }
}

async function selectZone(zone: DnsZone): Promise<void> {
  selectedZone.value = zone;
  if (!fleet.authToken) return;
  error.value = null;
  try {
    const data = await controlPlaneApi.listDnsRecords(fleet.authToken, zone.id);
    records.value = data.records;
  } catch (err) {
    error.value = err instanceof Error ? err.message : "Failed to load DNS records.";
  }
}

async function createZone(): Promise<void> {
  if (!fleet.authToken) {
    error.value = "Sign in as Admin/Operator in Settings to create DNS zones.";
    return;
  }
  error.value = null;
  feedback.value = null;
  try {
    await controlPlaneApi.createDnsZone(fleet.authToken, newZone.value);
    feedback.value = `Zone ${newZone.value.zone} created.`;
    newZone.value.zone = "";
    await loadZones();
  } catch (err) {
    error.value = err instanceof Error ? err.message : "Failed to create DNS zone.";
  }
}

async function createRecord(): Promise<void> {
  if (!selectedZone.value || !fleet.authToken) {
    error.value = "Select a zone and sign in to add records.";
    return;
  }
  error.value = null;
  try {
    await controlPlaneApi.createDnsRecord(fleet.authToken, selectedZone.value.id, newRecord.value);
    newRecord.value.value = "";
    await selectZone(selectedZone.value);
  } catch (err) {
    error.value = err instanceof Error ? err.message : "Failed to create DNS record.";
  }
}

async function deleteRecord(recordId: string): Promise<void> {
  if (!selectedZone.value || !fleet.authToken) return;
  try {
    await controlPlaneApi.deleteDnsRecord(fleet.authToken, selectedZone.value.id, recordId);
    await selectZone(selectedZone.value);
  } catch (err) {
    error.value = err instanceof Error ? err.message : "Failed to delete DNS record.";
  }
}

onMounted(loadZones);
</script>

<template>
  <section class="ru-page">
    <header>
      <h1 class="ru-page-title">DNS Zones</h1>
      <p class="ru-page-subtitle">Optional multi-server DNS zone and record management.</p>
    </header>

    <div v-if="error" class="ru-alert" role="alert">{{ error }}</div>
    <div v-if="feedback" class="ru-feedback" role="status">{{ feedback }}</div>

    <form class="ru-surface" style="padding: 16px; display: grid; grid-template-columns: repeat(auto-fit, minmax(180px, 1fr)); gap: 12px;" @submit.prevent="createZone">
      <select v-model="newZone.node_id" class="ru-input" required>
        <option v-for="n in fleet.nodes" :key="n.id" :value="n.id">{{ n.hostname }}</option>
      </select>
      <input v-model="newZone.zone" type="text" class="ru-input" placeholder="example.com" required />
      <input v-model="newZone.primary_ns" type="text" class="ru-input" placeholder="ns1.example.com." required />
      <input v-model="newZone.admin_email" type="text" class="ru-input" placeholder="admin.example.com." required />
      <button type="submit" class="ru-btn ru-btn--primary">Create Zone</button>
    </form>

    <div class="ru-table-wrap">
      <table class="ru-table">
        <thead>
          <tr>
            <th>Zone</th>
            <th>Primary NS</th>
            <th>TTL</th>
            <th>Sync Status</th>
            <th>Action</th>
          </tr>
        </thead>
        <tbody>
          <tr v-if="!loading && zones.length === 0">
            <td colspan="5" class="ru-muted">No DNS zones configured.</td>
          </tr>
          <tr v-for="z in zones" :key="z.id">
            <td class="ru-mono"><strong>{{ z.zone }}</strong></td>
            <td class="ru-mono">{{ z.primary_ns }}</td>
            <td class="ru-mono">{{ z.ttl }}</td>
            <td>{{ z.sync_status }}</td>
            <td>
              <button type="button" class="ru-btn" @click="selectZone(z)">Manage Records</button>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <div v-if="selectedZone" class="ru-surface" style="padding: 16px;">
      <h2 style="margin-bottom: 12px;">Records — {{ selectedZone.zone }}</h2>
      <form style="display: flex; gap: 8px; flex-wrap: wrap; margin-bottom: 12px;" @submit.prevent="createRecord">
        <input v-model="newRecord.name" type="text" class="ru-input" placeholder="@ or www" required />
        <select v-model="newRecord.record_type" class="ru-input">
          <option v-for="t in recordTypes" :key="t" :value="t">{{ t }}</option>
        </select>
        <input v-model="newRecord.value" type="text" class="ru-input" placeholder="192.0.2.1" required />
        <input v-model.number="newRecord.ttl" type="number" class="ru-input" min="60" max="86400" />
        <button type="submit" class="ru-btn ru-btn--primary">Add Record</button>
      </form>
      <table class="ru-table">
        <thead>
          <tr>
            <th>Name</th>
            <th>Type</th>
            <th>Value</th>
            <th>TTL</th>
            <th>Action</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="r in records" :key="r.id">
            <td class="ru-mono">{{ r.name }}</td>
            <td class="ru-mono">{{ r.record_type }}</td>
            <td class="ru-mono">{{ r.value }}</td>
            <td class="ru-mono">{{ r.ttl }}</td>
            <td>
              <button type="button" class="ru-btn" @click="deleteRecord(r.id)">Delete</button>
            </td>
          </tr>
        </tbody>
      </table>
    </div>
  </section>
</template>
