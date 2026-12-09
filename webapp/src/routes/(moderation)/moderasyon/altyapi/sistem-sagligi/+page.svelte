<script>
  import { afterNavigate } from '$app/navigation';
  import { api } from '#lib/api/index.js';
  import EmptyState from '#lib/components/ui/EmptyState.svelte';
  import Loader from '#lib/components/ui/Loader.svelte';
  import { icon } from '#lib/components/ui/icons.js';
  import { showToast } from '#lib/components/ui/toast.js';

  let isHealthLoading = $state(true);
  let healthData = $state(null);
  let healthError = $state(null);
  let verifyResults = $state(null);

  let incidents = $state([]);
  let isIncidentsLoading = $state(true);
  let activeIncidents = $derived(
    incidents.filter((i) => i.status !== 'resolved' && i.status !== 'Çözüldü')
  );

  async function loadHealth() {
    isHealthLoading = true;
    healthError = null;
    verifyResults = null;
    try {
      healthData = await api.getSystemHealth();
    } catch (err) {
      healthError = err.message || 'Sistem durumu alınamadı.';
    } finally {
      isHealthLoading = false;
    }
  }

  async function loadIncidents() {
    isIncidentsLoading = true;
    try {
      incidents = await api.getIncidents();
    } catch (err) {
      console.error('Olaylar yüklenemedi:', err);
    } finally {
      isIncidentsLoading = false;
    }
  }

  afterNavigate(() => {
    loadHealth();
    loadIncidents();
  });

  async function handleVerifyIntegrity() {
    verifyResults = 'loading';
    try {
      const res = await api.verifyTree();
      verifyResults = { success: true, data: res };
    } catch (err) {
      verifyResults = { success: false, message: err.message };
    }
  }

  function getSeverityVariant(sev) {
    const val = (sev || '').toLowerCase();
    if (val === 'yüksek' || val === 'kesinti' || val === 'high' || val === 'critical')
      return 'danger';
    if (val === 'orta' || val === 'yavas' || val === 'medium' || val === 'degraded')
      return 'warning';
    return 'primary';
  }

  function getStatusVariant(st) {
    const val = (st || '').toLowerCase();
    if (val === 'çözüldü' || val === 'resolved') return 'success';
    if (val === 'araştırılıyor' || val === 'investigating' || val === 'pending') return 'warning';
    return 'secondary';
  }

  async function copyHeadHash(head) {
    try {
      await navigator.clipboard.writeText(head.hash);
      showToast(`${head.key} özeti panoya kopyalandı.`, 'success');
    } catch {
      showToast(`${head.key}: ${head.hash}`, 'info');
    }
  }
</script>

<svelte:head>
  <title>Sistem Sağlığı - Moderasyon - Kepçe</title>
</svelte:head>

<div>
  {#if isHealthLoading}
    <div class="stats-placeholder">
      <Loader size={48} />
    </div>
  {:else if healthError}
    <EmptyState statusCode={500} desc={healthError} />
  {:else if healthData}
    <!-- Sayfa Başı Aksiyon Çubuğu -->
    <div class="admin-top-action-bar u-flex u-items-center u-justify-between u-mb-lg u-gap-sm">
      <div class="u-min-w-0">
        <h2 class="u-text-lg u-font-bold u-mb-xs">Sistem Sağlığı</h2>
        <div class="u-text-sm u-color-muted u-flex u-items-center u-gap-xs u-flex-wrap">
          Sistem Durumu:
          <span
            class="c-badge c-badge--{healthData.status === 'healthy'
              ? 'success'
              : 'danger'} c-badge--sm"
          >
            <span>{healthData.status === 'healthy' ? 'Sağlıklı' : 'Sorunlu'}</span>
          </span>
        </div>
      </div>
      <button
        class="btn btn--primary u-flex-shrink-0 btn-admin-top-action"
        onclick={handleVerifyIntegrity}
      >
        <span class="u-hidden-mobile">Bütünlüğü doğrula</span>
        <span class="u-hidden-desktop">{@html icon('system', 16)}</span>
      </button>
    </div>

    <!-- Bütünlük Taraması Sonuçları (Geri Bildirim) -->
    <section id="verify-results">
      {#if verifyResults === 'loading'}
        <div class="stats-placeholder u-mb-lg"><Loader size={48} /></div>
      {:else if verifyResults}
        <div class="u-mb-lg">
          {#if verifyResults.success}
            {#if verifyResults.data.is_valid}
              <div class="admin-alert admin-alert--success">
                <strong>Sistem bütünlüğü onaylandı!</strong>
                Tüm {healthData.total_nodes || verifyResults.data.node_count || 0} node başarıyla doğrulandı.
                Hiçbir bozulma saptanmadı.
              </div>
            {:else}
              <div class="admin-alert admin-alert--error">
                <strong>Bozulma Saptandı!</strong>
                {verifyResults.data.corrupted_count ?? 0} adet node geçersiz hash değerine sahip.
                <div class="u-mt-xs">
                  <code>{@html (verifyResults.data.corrupted_hashes || []).join('<br>')}</code>
                </div>
              </div>
            {/if}
          {:else}
            <div class="admin-alert admin-alert--error">
              <strong>Hata Oluştu!</strong>
              {verifyResults.message}
            </div>
          {/if}
        </div>
      {/if}
    </section>

    <!-- Genel Durum (Fingerprint) -->
    <div
      class="admin-preview-card u-p-md u-mb-lg u-flex u-items-center u-justify-between u-flex-wrap u-gap-sm"
    >
      <span class="u-font-bold u-text-sm">Global Fingerprint (Root Hash)</span>
      <code class="u-text-xs u-color-muted u-break-all u-min-w-0"
        >{healthData.global_fingerprint || '-'}</code
      >
    </div>

    <h2 class="u-text-sm u-font-bold u-color-muted u-mb-sm u-mt-lg">Node İstatistikleri</h2>

    <!-- Hero Total Card -->
    <div class="admin-preview-card admin-preview-card--sunken u-p-lg u-text-center u-mb-md">
      <div class="u-text-xs u-color-muted u-font-bold u-mb-xs">TOPLAM AKTİF NODE</div>
      <div class="u-text-4xl u-font-black u-color-primary">
        {Object.values(healthData.node_counts || {}).reduce((a, b) => a + b, 0)}
      </div>
    </div>

    <!-- 4-Column Breakdown Grid -->
    <div class="admin-filter-grid-4 u-gap-sm u-mb-lg">
      {#each Object.entries(healthData.node_counts || {}) as [label, count]}
        <div class="admin-preview-card u-p-md u-text-center">
          <div class="u-text-xs u-color-muted u-font-bold u-mb-xs">{label.toUpperCase()}</div>
          <div class="u-text-2xl u-font-black">{count}</div>
        </div>
      {/each}
    </div>

    <!-- 5. Active headers in table format -->
    <h2 class="u-text-sm u-font-bold u-color-muted u-mb-sm u-mt-lg">Aktif Başlıklar (Heads)</h2>
    <div class="admin-table-wrapper admin-table-wrapper--no-scroll">
      <table class="admin-table admin-table--hybrid">
        <thead>
          <tr>
            <th>Key</th>
            <th>Hash</th>
            <th class="col-actions">Aksiyonlar</th>
          </tr>
        </thead>
        <tbody>
          {#if healthData.heads && healthData.heads.length > 0}
            {#each healthData.heads as head}
              <tr data-id={head.key}>
                <td><div class="admin-table-cell--primary">{head.key}</div></td>
                <td
                  ><div class="admin-table-cell--meta">
                    <code>{head.hash.substring(0, 16)}...</code>
                  </div></td
                >
                <td class="col-actions">
                  <div class="u-flex u-items-center u-gap-xs u-justify-end">
                    <button
                      type="button"
                      class="btn-icon"
                      aria-label="Hash değerini kopyala"
                      title={head.hash}
                      onclick={() => copyHeadHash(head)}
                    >
                      {@html icon('copy', 16)}
                    </button>
                  </div>
                </td>
              </tr>
            {/each}
          {:else}
            <tr>
              <td colspan="3"
                ><div class="u-text-center u-color-muted u-p-md">Kayıt bulunamadı.</div></td
              >
            </tr>
          {/if}
        </tbody>
      </table>
    </div>

    <!-- 6. Active incidents -->
    <h2 class="u-text-sm u-font-bold u-color-muted u-mb-sm u-mt-lg">Aktif Olaylar</h2>
    {#if isIncidentsLoading}
      <div class="stats-placeholder u-p-md"><Loader size={32} /></div>
    {:else}
      <div class="admin-table-wrapper admin-table-wrapper--no-scroll">
        <table class="admin-table admin-table--hybrid">
          <thead>
            <tr>
              <th>Olay</th>
              <th>Önem</th>
              <th>Durum</th>
              <th class="col-actions">Aksiyonlar</th>
            </tr>
          </thead>
          <tbody>
            {#if activeIncidents.length > 0}
              {#each activeIncidents as incident}
                <tr data-id={incident.id}>
                  <td><div class="admin-table-cell--primary">{incident.title}</div></td>
                  <td>
                    <span
                      class="c-badge c-badge--{getSeverityVariant(
                        incident.severity || incident.impact
                      )} c-badge--sm"
                    >
                      <span>{(incident.severity || incident.impact || '').toUpperCase()}</span>
                    </span>
                  </td>
                  <td>
                    <span class="c-badge c-badge--{getStatusVariant(incident.status)} c-badge--sm">
                      <span>{incident.status}</span>
                    </span>
                  </td>
                  <td class="col-actions">
                    <div class="u-flex u-items-center u-gap-xs u-justify-end">
                      <a
                        href="/moderasyon/altyapi/olaylar"
                        class="btn-icon"
                        aria-label="İncele"
                        title="İncele"
                      >
                        {@html icon('search', 16)}
                      </a>
                    </div>
                  </td>
                </tr>
              {/each}
            {:else}
              <tr>
                <td colspan="4"
                  ><div class="u-text-center u-color-muted u-p-md">
                    Aktif olay bulunmamaktadır.
                  </div></td
                >
              </tr>
            {/if}
          </tbody>
        </table>
      </div>
    {/if}
  {/if}
</div>
