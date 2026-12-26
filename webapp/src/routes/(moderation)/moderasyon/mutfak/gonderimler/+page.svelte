<script>
  import { onMount } from 'svelte';
  import { api } from '#lib/api/index.js';
  import Loader from '#lib/components/ui/Loader.svelte';
  import EmptyState from '#lib/components/ui/EmptyState.svelte';
  import FilterBar from '#lib/components/ui/FilterBar.svelte';
  import Modal from '#lib/components/ui/Modal.svelte';
  import ImageLightbox from '#lib/components/ui/ImageLightbox.svelte';
  import ActionMenu from '#lib/components/features/menus/ActionMenu.svelte';
  import { icon } from '#lib/components/ui/icons.js';
  import { showToast } from '#lib/components/ui/toast.js';

  let submissions = $state([]);
  let isLoading = $state(true);
  let statusFilter = $state('pending');
  let isUpdating = $state(null);
  let rejectTarget = $state(null);
  let rejectKind = $state('operator_invalid');
  let draftState = $state({ isOpen: false, loading: false, item: null });
  let lightboxState = $state({ isOpen: false, src: '', title: '', subtitle: '' });

  const STATUS_LABELS = {
    queued: 'Kuyrukta',
    processing: 'İşleniyor',
    pending: 'Bekliyor',
    needs_review: 'İnceleme Bekliyor',
    queued_retry: 'Yeniden Denenecek',
    approved: 'Onaylandı',
    rejected: 'Reddedildi'
  };

  const REJECT_KIND_LABELS = {
    operator_invalid: 'Geçersiz',
    operator_spam: 'Spam',
    system_error: 'Sistem Hatası',
    visual_gate: 'Alakasız Görsel'
  };

  const STATUS_OPTIONS = [
    { label: 'Onay Bekleyenler', value: 'pending' },
    { label: 'Onaylananlar', value: 'approved' },
    { label: 'Reddedilenler', value: 'rejected' },
    { label: 'Tümü', value: '' }
  ];

  async function fetchSubmissions() {
    isLoading = true;
    try {
      submissions = await api.getSubmissions(statusFilter);
    } catch (err) {
      showToast(err.message || 'Gönderimler yüklenemedi.', 'error');
    } finally {
      isLoading = false;
    }
  }

  onMount(() => {
    fetchSubmissions();
  });

  function handleFilterChange(newVal) {
    statusFilter = newVal;
    fetchSubmissions();
  }

  const REJECT_OPTIONS = [
    {
      kind: 'operator_invalid',
      title: 'Geçersiz Belge',
      desc: 'Menü eksik, okunaksız veya yanlış döneme ait. Dosya kara listeye alınmaz.'
    },
    {
      kind: 'system_error',
      title: 'Sistem Hatası',
      desc: 'OCR veya geçici altyapı hatası. Tekrar yükleme engellenmez.'
    },
    {
      kind: 'operator_spam',
      title: 'Spam / Kötü Niyet',
      desc: "Alakasız veya kötü niyetli gönderim. Dosya hash'i kara listeye alınır."
    }
  ];

  async function updateStatus(id, newStatus, rejectKind = null) {
    isUpdating = id;
    try {
      await api.updateSubmissionStatus(id, newStatus, rejectKind);
      rejectTarget = null;
      showToast(newStatus === 'approved' ? 'Gönderim onaylandı.' : 'Gönderim reddedildi.');
      fetchSubmissions();
    } catch (err) {
      showToast(err.message || 'İşlem başarısız.', 'error');
    } finally {
      isUpdating = null;
    }
  }

  function getRowActions(sub) {
    const items = [];
    if (sub.has_draft) {
      items.push({
        label: 'Taslağı Gör',
        icon: 'eye',
        onClick: () => openDraftPreview(sub.id)
      });
    }
    if (sub.status === 'rejected') {
      items.push({
        label: 'Engeli Kaldır ve Yeniden İşle',
        icon: 'rotate-ccw',
        variant: 'accent',
        onClick: () => handleUnblock(sub.id)
      });
    } else {
      if (sub.status !== 'approved') {
        items.push({
          label: 'Onayla ve Yayına Al',
          icon: 'checkCircle',
          variant: 'accent',
          onClick: () => updateStatus(sub.id, 'approved')
        });
      }
      items.push({
        label: 'Reddet...',
        icon: 'close',
        variant: 'danger',
        onClick: () => {
          rejectKind = 'operator_invalid';
          rejectTarget = sub;
        }
      });
    }
    return items;
  }

  async function handleUnblock(id) {
    isUpdating = id;
    try {
      await api.unblockSubmission(id, true);
      showToast('Engel kaldırıldı, gönderim yeniden işleme kuyruğuna alındı.');
      fetchSubmissions();
    } catch (err) {
      showToast(err.message || 'Engel kaldırılamadı.', 'error');
    } finally {
      isUpdating = null;
    }
  }

  function isImageFile(name) {
    return /\.(jpe?g|png|webp|gif)$/i.test(String(name || ''));
  }

  function submissionFileUrl(subId, fileName) {
    return `/api/v1/moderation/submissions/${subId}/file?name=${encodeURIComponent(fileName)}`;
  }

  async function openDraftPreview(subId) {
    draftState = { isOpen: true, loading: true, item: null };
    try {
      const data = await api.getSubmissionDraft(subId);
      draftState = { isOpen: true, loading: false, item: data };
    } catch (err) {
      draftState = { isOpen: false, loading: false, item: null };
      showToast(err.message || 'Taslak yüklenemedi.', 'error');
    }
  }

  function extractMenuEntries(payload) {
    if (!payload) return [];
    const menuMap =
      payload.type === 'DailyMenu'
        ? payload.data
        : payload.type === 'Compound'
          ? payload.data?.menu
          : null;
    if (!menuMap || typeof menuMap !== 'object') return [];
    return Object.keys(menuMap)
      .sort()
      .map((date) => {
        const normal = menuMap[date]?.normal || {};
        const formatMeal = (items) =>
          (items || [])
            .map((item) => {
              if (item.takeaway_id) return `Al-Götür: ${item.takeaway_id}`;
              return (item.alternatives || []).map((a) => a.name).join(' / ');
            })
            .filter(Boolean);
        return {
          date,
          breakfast: formatMeal(normal.breakfast),
          lunch: formatMeal(normal.lunch),
          dinner: formatMeal(normal.dinner)
        };
      });
  }

  function extractPricingItems(payload) {
    if (!payload) return [];
    if (payload.type === 'OfficialPricing') return payload.data?.items || [];
    if (payload.type === 'Compound') return payload.data?.pricing?.items || [];
    return [];
  }

  function extractTakeawayData(payload) {
    if (!payload) return null;
    if (payload.type === 'Takeaway') return payload.data || null;
    if (payload.type === 'Compound') return payload.data?.takeaway || null;
    return null;
  }

  async function handleBanUser(userId, username) {
    if (!confirm(`${username} adlı kullanıcıyı yasaklamak istediğinizden emin misiniz?`)) {
      return;
    }
    try {
      await api.banUser(userId);
      showToast(`${username} kullanıcısı yasaklandı.`, 'danger');
      fetchSubmissions();
    } catch (err) {
      showToast(err.message || 'Kullanıcı yasaklanamadı.', 'error');
    }
  }
</script>

<svelte:head>
  <title>Menü Gönderimleri - Moderasyon - Kepçe</title>
</svelte:head>

<FilterBar items={STATUS_OPTIONS} activeValue={statusFilter} onSelect={handleFilterChange} />

{#if isLoading}
  <div class="stats-placeholder">
    <Loader size={48} />
  </div>
{:else if submissions.length === 0}
  <EmptyState
    iconName="inbox"
    title="Gönderim Bulunamadı"
    desc="Seçilen filtreye uygun menü gönderimi bulunmuyor."
  />
{:else}
  <div class="table-wrapper">
    <table class="admin-table admin-table--hybrid">
      <thead>
        <tr>
          <th>ID</th>
          <th>Gönderen</th>
          <th>Şehir</th>
          <th>Dönem</th>
          <th>Dosyalar & Not</th>
          <th>Tarih</th>
          <th>Durum</th>
          <th class="col-actions">Aksiyonlar</th>
        </tr>
      </thead>
      <tbody>
        {#each submissions as sub (sub.id)}
          <tr class={sub.user_is_banned ? 'u-opacity-50' : ''}>
            <td>#{sub.id}</td>
            <td>
              {#if sub.username}
                <div class="u-flex u-flex-col u-gap-2xs">
                  <span class="u-font-bold">{sub.username}</span>
                  {#if sub.user_is_banned}
                    <span class="c-badge-pill c-badge-pill--danger">Yasaklı</span>
                  {:else if sub.user_id}
                    <button
                      type="button"
                      class="u-bg-transparent u-border-none u-color-danger u-cursor-pointer u-text-xs u-p-0 u-text-left"
                      onclick={() => handleBanUser(sub.user_id, sub.username)}
                    >
                      Kullanıcıyı Yasakla
                    </button>
                  {/if}
                </div>
              {:else}
                <span class="u-color-muted">Misafir (Anonim)</span>
              {/if}
            </td>
            <td><strong>{sub.city_slug}</strong></td>
            <td>{sub.month}/{sub.year}</td>
            <td>
              {#if sub.files && sub.files.length > 0}
                <div class="u-flex u-flex-wrap u-gap-2xs u-mb-2xs">
                  {#each sub.files as file}
                    {#if isImageFile(file)}
                      <button
                        type="button"
                        class="btn btn--xs btn--secondary btn--squish"
                        onclick={() =>
                          (lightboxState = {
                            isOpen: true,
                            src: submissionFileUrl(sub.id, file),
                            title: `${sub.city_slug} (${sub.month}/${sub.year})`,
                            subtitle: file
                          })}
                      >
                        {file}
                      </button>
                    {:else}
                      <a
                        href={submissionFileUrl(sub.id, file)}
                        target="_blank"
                        rel="noopener noreferrer"
                        class="btn btn--xs btn--secondary btn--squish"
                      >
                        {file}
                      </a>
                    {/if}
                  {/each}
                </div>
              {/if}
              <div class="u-max-w-xs u-truncate" title={sub.notes || ''}>
                {sub.notes || '-'}
              </div>
              {#if sub.diagnostics}
                <div class="u-max-w-xs u-truncate u-text-xs u-color-muted" title={sub.diagnostics}>
                  {sub.diagnostics}
                </div>
              {/if}
            </td>
            <td>
              {sub.created_at ? new Date(sub.created_at).toLocaleDateString('tr-TR') : '-'}
            </td>
            <td>
              {#if sub.status === 'approved'}
                <span class="c-badge-pill c-badge-pill--positive">Onaylandı</span>
              {:else if sub.status === 'rejected'}
                <span class="c-badge-pill c-badge-pill--danger">
                  Reddedildi{sub.reject_kind
                    ? ` (${REJECT_KIND_LABELS[sub.reject_kind] || sub.reject_kind})`
                    : ''}
                </span>
              {:else}
                <span class="c-badge-pill c-badge-pill--warning">
                  {STATUS_LABELS[sub.status] || sub.status}
                </span>
              {/if}
            </td>
            <td class="col-actions">
              <ActionMenu items={getRowActions(sub)} />
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/if}

{#if draftState.isOpen}
  {@const draft = draftState.item}
  {@const menuEntries = extractMenuEntries(draft?.draft_payload)}
  {@const pricingItems = extractPricingItems(draft?.draft_payload)}
  {@const takeawayData = extractTakeawayData(draft?.draft_payload)}
  <Modal
    options={{
      title: draft ? `Taslak Önizleme (#${draft.id} - ${draft.city_slug})` : 'Taslak Önizleme',
      iconHtml: icon('eye', 22),
      variant: 'wide'
    }}
    onClose={() => (draftState = { isOpen: false, loading: false, item: null })}
  >
    {#snippet children()}
      {#if draftState.loading}
        <div class="stats-placeholder">
          <Loader size={36} />
        </div>
      {:else if !draft?.draft_payload}
        <p class="draft-preview-meta">Bu gönderim için kayıtlı bir taslak bulunmuyor.</p>
      {:else}
        {#if draft.diagnostics}
          <p class="draft-preview-meta">{draft.diagnostics}</p>
        {/if}
        <div class="draft-preview-list">
          {#if menuEntries.length > 0}
            <div class="draft-preview-card">
              <h3 class="draft-preview-card__title">Günlük Menü ({menuEntries.length} gün)</h3>
              {#each menuEntries as entry (entry.date)}
                <div class="u-mb-xs">
                  <div class="u-text-xs u-font-bold">{entry.date}</div>
                  {#if entry.breakfast.length > 0}
                    <div class="u-text-xs u-color-muted">
                      Kahvaltı: {entry.breakfast.join(', ')}
                    </div>
                  {/if}
                  {#if entry.lunch.length > 0}
                    <div class="u-text-xs u-color-muted">
                      Öğle: {entry.lunch.join(', ')}
                    </div>
                  {/if}
                  {#if entry.dinner.length > 0}
                    <div class="u-text-xs u-color-muted">
                      Akşam: {entry.dinner.join(', ')}
                    </div>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}

          {#if pricingItems.length > 0}
            <div class="draft-preview-card">
              <h3 class="draft-preview-card__title">Fiyat Listesi ({pricingItems.length} kalem)</h3>
              <ul class="draft-preview-items">
                {#each pricingItems as item}
                  <li>
                    {item.category_name} ({item.meal_type}){item.portion_amount
                      ? ` - ${item.portion_amount}`
                      : ''}: {item.price} TL
                  </li>
                {/each}
              </ul>
            </div>
          {/if}

          {#if takeawayData?.packages?.length > 0}
            <div class="draft-preview-card">
              <h3 class="draft-preview-card__title">
                Al-Götür Paketleri ({takeawayData.packages.length} paket)
              </h3>
              {#each takeawayData.packages as pkg}
                <div class="u-mb-xs">
                  <div class="u-text-xs u-font-bold">{pkg.package_name}</div>
                  <ul class="draft-preview-items">
                    {#each pkg.slots || [] as slot}
                      <li>
                        {(slot.items || []).map((i) => i.dish_name).join(' / ')}
                      </li>
                    {/each}
                  </ul>
                </div>
              {/each}
              {#if takeawayData.daily_schedule?.length > 0}
                <div class="u-text-xs u-font-bold u-mt-sm">Günlük Eşleşme</div>
                <ul class="draft-preview-items">
                  {#each takeawayData.daily_schedule as sched}
                    <li>{sched.date}: {(sched.packages || []).join(', ')}</li>
                  {/each}
                </ul>
              {/if}
            </div>
          {/if}
        </div>
      {/if}
    {/snippet}
    {#snippet footer()}
      <button
        type="button"
        class="btn btn--secondary btn--squish"
        onclick={() => (draftState = { isOpen: false, loading: false, item: null })}
      >
        Kapat
      </button>
      {#if draft && draft.status !== 'approved' && draft.draft_payload}
        <button
          type="button"
          class="btn btn--primary btn--squish"
          disabled={isUpdating === draft.id}
          onclick={async () => {
            const id = draft.id;
            draftState = { isOpen: false, loading: false, item: null };
            await updateStatus(id, 'approved');
          }}
        >
          Onayla ve Yayına Al
        </button>
      {/if}
    {/snippet}
  </Modal>
{/if}

{#if rejectTarget}
  <Modal
    options={{
      title: `Gönderimi Reddet (#${rejectTarget.id} - ${rejectTarget.city_slug})`,
      iconHtml: icon('alert', 22),
      iconVariant: 'danger'
    }}
    onClose={() => (rejectTarget = null)}
  >
    {#snippet children()}
      <div class="c-boxed-list">
        {#each REJECT_OPTIONS as opt (opt.kind)}
          <label class="c-list-row">
            <div class="c-list-row__content">
              <span class="c-list-row__title">{opt.title}</span>
              <span class="c-list-row__desc">{opt.desc}</span>
            </div>
            <div class="c-list-row__control">
              <input
                type="radio"
                class="c-input-hidden"
                name="reject-kind"
                value={opt.kind}
                bind:group={rejectKind}
              />
              <div class="c-radio"></div>
            </div>
          </label>
        {/each}
      </div>
    {/snippet}
    {#snippet footer()}
      <button
        type="button"
        class="btn btn--secondary btn--squish"
        onclick={() => (rejectTarget = null)}
      >
        Vazgeç
      </button>
      <button
        type="button"
        class="btn btn--danger btn--squish"
        disabled={isUpdating === rejectTarget.id}
        onclick={() => updateStatus(rejectTarget.id, 'rejected', rejectKind)}
      >
        Reddet
      </button>
    {/snippet}
  </Modal>
{/if}

<ImageLightbox
  isOpen={lightboxState.isOpen}
  src={lightboxState.src}
  title={lightboxState.title}
  subtitle={lightboxState.subtitle}
  originalUrl={lightboxState.src}
  onClose={() => (lightboxState = { ...lightboxState, isOpen: false })}
/>
