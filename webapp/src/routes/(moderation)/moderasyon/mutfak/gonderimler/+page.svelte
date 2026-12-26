<script>
  import { onMount } from 'svelte';
  import { api } from '#lib/api/index.js';
  import Loader from '#lib/components/ui/Loader.svelte';
  import EmptyState from '#lib/components/ui/EmptyState.svelte';
  import FilterBar from '#lib/components/ui/FilterBar.svelte';
  import ImageLightbox from '#lib/components/ui/ImageLightbox.svelte';
  import { showToast } from '#lib/components/ui/toast.js';

  let submissions = $state([]);
  let isLoading = $state(true);
  let statusFilter = $state('pending');
  let isUpdating = $state(null);
  let rejectMenuId = $state(null);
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

  async function updateStatus(id, newStatus, rejectKind = null) {
    isUpdating = id;
    try {
      await api.updateSubmissionStatus(id, newStatus, rejectKind);
      rejectMenuId = null;
      showToast(newStatus === 'approved' ? 'Gönderim onaylandı.' : 'Gönderim reddedildi.');
      fetchSubmissions();
    } catch (err) {
      showToast(err.message || 'İşlem başarısız.', 'error');
    } finally {
      isUpdating = null;
    }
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
  <div class="admin-table-wrapper">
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
                    <span class="admin-slot-dish-tag admin-slot-dish-tag--alt">Yasaklı</span>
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
                        class="btn btn--2xs btn--secondary btn--squish"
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
                        class="btn btn--2xs btn--secondary btn--squish"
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
                <span class="admin-slot-dish-tag">Onaylandı</span>
              {:else if sub.status === 'rejected'}
                <span class="admin-slot-dish-tag admin-slot-dish-tag--alt">
                  Reddedildi{sub.reject_kind
                    ? ` (${REJECT_KIND_LABELS[sub.reject_kind] || sub.reject_kind})`
                    : ''}
                </span>
              {:else}
                <span class="admin-slot-dish-tag admin-slot-dish-tag--alt">
                  {STATUS_LABELS[sub.status] || sub.status}
                </span>
              {/if}
            </td>
            <td class="col-actions">
              <div class="u-flex u-items-center u-gap-xs">
                {#if sub.status === 'rejected'}
                  <button
                    type="button"
                    class="btn btn--2xs btn--primary btn--squish"
                    disabled={isUpdating === sub.id}
                    onclick={() => handleUnblock(sub.id)}
                  >
                    Engeli Kaldır
                  </button>
                {:else if rejectMenuId === sub.id}
                  <button
                    type="button"
                    class="btn btn--2xs btn--secondary btn--squish"
                    disabled={isUpdating === sub.id}
                    onclick={() => updateStatus(sub.id, 'rejected', 'operator_invalid')}
                  >
                    Geçersiz
                  </button>
                  <button
                    type="button"
                    class="btn btn--2xs btn--secondary btn--squish"
                    disabled={isUpdating === sub.id}
                    onclick={() => updateStatus(sub.id, 'rejected', 'system_error')}
                  >
                    Sistem Hatası
                  </button>
                  <button
                    type="button"
                    class="btn btn--2xs btn--secondary btn--squish"
                    disabled={isUpdating === sub.id}
                    onclick={() => updateStatus(sub.id, 'rejected', 'operator_spam')}
                  >
                    Spam
                  </button>
                  <button
                    type="button"
                    class="btn btn--2xs btn--ghost btn--squish"
                    disabled={isUpdating === sub.id}
                    onclick={() => (rejectMenuId = null)}
                  >
                    Vazgeç
                  </button>
                {:else}
                  {#if sub.status !== 'approved'}
                    <button
                      type="button"
                      class="btn btn--2xs btn--primary btn--squish"
                      disabled={isUpdating === sub.id}
                      onclick={() => updateStatus(sub.id, 'approved')}
                    >
                      Onayla
                    </button>
                  {/if}
                  <button
                    type="button"
                    class="btn btn--2xs btn--secondary btn--squish"
                    disabled={isUpdating === sub.id}
                    onclick={() => (rejectMenuId = sub.id)}
                  >
                    Reddet
                  </button>
                {/if}
              </div>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/if}

<ImageLightbox
  isOpen={lightboxState.isOpen}
  src={lightboxState.src}
  title={lightboxState.title}
  subtitle={lightboxState.subtitle}
  originalUrl={lightboxState.src}
  onClose={() => (lightboxState = { ...lightboxState, isOpen: false })}
/>
