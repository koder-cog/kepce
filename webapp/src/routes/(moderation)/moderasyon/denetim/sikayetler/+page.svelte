<script>
  import { onMount } from 'svelte';
  import { api } from '#lib/api/index.js';
  import EmptyState from '#lib/components/ui/EmptyState.svelte';
  import Loader from '#lib/components/ui/Loader.svelte';
  import Modal from '#lib/components/ui/Modal.svelte';
  import { icon } from '#lib/components/ui/icons.js';
  import { showToast } from '#lib/components/ui/toast.js';
  import { createModal } from '#lib/components/ui/modal.js';
  import { slide, fade } from 'svelte/transition';
  import { flip } from 'svelte/animate';
  import { getDuration } from '#lib/dom/motion.js';
  import { page } from '$app/state';
  import FilterBar from '#lib/components/ui/FilterBar.svelte';

  // Tab mapping:
  // "content": İçerik Şikayetleri (Comment, User)
  // "menu": Menü & Bot Hataları
  // "contact": İletişim Mesajları
  let complaintTab = $derived(
    page.url.searchParams.get('tip') === 'hata'
      ? 'menu'
      : page.url.searchParams.get('tip') === 'iletisim'
        ? 'contact'
        : 'content'
  );

  let activeReportFilter = $state('pending'); // 'pending' | 'resolved' | 'dismissed'

  let isLoading = $state(true);
  let allReports = $state([]);
  let contactMessages = $state([]);
  import Pagination from '#lib/components/ui/Pagination.svelte';
  import { navigateToPage } from '#lib/utils/pagination.js';

  let errorMsg = $state(null);
  let limit = 20;
  let urlPage = $derived(parseInt(page.url.searchParams.get('sayfa') || '1', 10) || 1);
  let currentPage = $state(1);

  // Filter lists based on tab, status and source
  let items = $derived.by(() => {
    if (complaintTab === 'content') {
      return allReports.filter(
        (r) => (r.type === 'comment' || r.type === 'user') && r.status === activeReportFilter
      );
    } else if (complaintTab === 'menu') {
      return allReports.filter(
        (r) => (r.type === 'menu' || r.type === 'bot') && r.status === activeReportFilter
      );
    } else if (complaintTab === 'contact') {
      return contactMessages.filter((m) => m.status === activeReportFilter);
    }
    return [];
  });

  let totalItems = $derived(items.length);
  let totalPages = $derived(Math.ceil(totalItems / limit) || 1);

  $effect(() => {
    currentPage = Math.max(1, Math.min(urlPage, totalPages));
  });

  let paginatedItems = $derived.by(() => {
    const start = (currentPage - 1) * limit;
    return items.slice(start, start + limit);
  });

  function handlePageChange(newPage) {
    navigateToPage(newPage, (p) => {
      currentPage = p;
    });
  }

  $effect(() => {
    let ignore = false;
    async function fetchData() {
      isLoading = true;
      errorMsg = null;
      try {
        if (complaintTab === 'contact') {
          let result = await api.getContactMessages();
          if (!ignore) contactMessages = result;
        } else {
          let result = await api.getReports('');
          if (!ignore) allReports = result;
        }
      } catch (err) {
        if (!ignore) errorMsg = err.message || 'Bir hata oluştu.';
      } finally {
        if (!ignore) isLoading = false;
      }
    }
    fetchData();
    return () => {
      ignore = true;
    };
  });

  // Generic Update Status Action
  async function changeReportStatus(id, newStatus, isContact = false) {
    try {
      if (isContact) {
        await api.updateContactMessageStatus(id, newStatus);
        contactMessages = contactMessages.map((m) =>
          m.id === id ? { ...m, status: newStatus } : m
        );
        showToast('İletişim mesajı güncellendi.', 'success');
      } else {
        await api.updateReportStatus(id, newStatus);
        allReports = allReports.map((r) => (r.id === id ? { ...r, status: newStatus } : r));
        showToast('Durum güncellendi.', 'success');
      }
    } catch (err) {
      showToast(err.message, 'error');
    }
  }

  function deleteReportPrompt(id, isContact = false) {
    createModal({
      title: 'Kalıcı silme',
      iconHtml: icon('alert', 24),
      iconColor: 'danger',
      contentHtml: '<p>Kalıcı olarak silmek üzeresin. Bu işlem geri alınamaz. Emin misin?</p>',
      buttons: [
        { label: 'İptal', variant: 'secondary' },
        {
          label: 'Evet, Sil',
          variant: 'danger',
          onClick: async () => {
            try {
              if (isContact) {
                await api.deleteContactMessage(id);
                contactMessages = contactMessages.filter((m) => m.id !== id);
              } else {
                await api.deleteReport(id);
                allReports = allReports.filter((r) => r.id !== id);
              }
              showToast('Kalıcı olarak silindi.', 'danger');
            } catch (err) {
              showToast(err.message, 'error');
              return false;
            }
          }
        }
      ]
    });
  }

  let expandedReplies = $state({});
  let loadingReplies = $state({});

  async function toggleReplies(id) {
    if (expandedReplies[id]) {
      delete expandedReplies[id];
      expandedReplies = { ...expandedReplies };
      return;
    }

    loadingReplies[id] = true;
    try {
      const res = await api.getContactMessageReplies(id);
      expandedReplies[id] = res;
      expandedReplies = { ...expandedReplies };
    } catch (err) {
      showToast(err.message || 'Yanıt geçmişi yüklenemedi.', 'error');
    } finally {
      loadingReplies[id] = false;
    }
  }

  const REPLY_TEMPLATES = [
    {
      label: 'Menü Güncellendi',
      text: 'Merhaba, bildirdiğiniz menü bilgisi incelenmiş ve sistemde güncellenmiştir. Geri bildiriminiz için teşekkür ederiz.'
    },
    {
      label: 'Hata Giderildi',
      text: 'Merhaba, karşılaştığınız teknik aksaklık giderilmiştir. Deneyiminiz için teşekkür ederiz.'
    },
    {
      label: 'Öneri Alındı',
      text: 'Merhaba, geri bildiriminiz ve öneriniz için teşekkür ederiz. İncelemeye alınmıştır.'
    }
  ];

  let replyTarget = $state(null);
  let replyText = $state('');
  let isSendingReply = $state(false);

  function openReplyModal(item) {
    replyTarget = item;
    replyText = '';
  }

  async function submitContactReply() {
    if (!replyTarget) return;
    const text = replyText.trim();
    if (!text) {
      showToast('Lütfen bir yanıt metni yazınız.', 'warning');
      return;
    }
    isSendingReply = true;
    try {
      const res = await api.replyToContactMessage(replyTarget.id, text);
      if (res?.email_sent === false) {
        showToast('Yanıt kaydedildi ancak e-posta gönderilemedi.', 'warning');
      } else {
        showToast('E-posta yanıtı gönderildi ve durum güncellendi.', 'success');
      }
      contactMessages = contactMessages.map((m) =>
        m.id === replyTarget.id ? { ...m, status: 'resolved' } : m
      );
      replyTarget = null;
      replyText = '';
    } catch (err) {
      showToast(err.message || 'Yanıt gönderilemedi.', 'error');
    } finally {
      isSendingReply = false;
    }
  }

  function mealTypeLabel(mealType) {
    if (mealType === 'breakfast') return 'Kahvaltı';
    if (mealType === 'lunch') return 'Öğle';
    if (mealType === 'dinner') return 'Akşam';
    return mealType || '';
  }

  function buildTabelaUrl(item, focusMode) {
    const params = new URLSearchParams();
    if (item.target_menu?.city_slug) params.set('sehir', item.target_menu.city_slug);
    if (item.target_menu?.serve_date) params.set('gun', item.target_menu.serve_date);
    if (item.menu_id) params.set('menu_id', String(item.menu_id));
    if (focusMode) params.set('odak', focusMode);
    return `/moderasyon/mutfak/tabela?${params.toString()}`;
  }

  function formatDate(isoString) {
    if (!isoString) return 'Bilinmeyen Tarih';
    return isoString.substring(0, 10).replace(/-/g, '.') + ' ' + isoString.substring(11, 16);
  }

  const typeLabels = {
    comment: 'Yorum Şikayeti',
    user: 'Kullanıcı Şikayeti',
    menu: 'Menü Hatası',
    bot: 'Yapay Zeka Hatası'
  };
</script>

<svelte:head>
  <title>Şikayetler - Moderasyon - Kepçe</title>
</svelte:head>

<div class="u-mb-lg u-flex u-flex-justify-between u-flex-align-center u-flex-wrap u-gap-md">
  <FilterBar
    items={[
      { label: 'Bekleyenler', value: 'pending' },
      { label: 'Çözülenler', value: 'resolved' },
      { label: 'Göz Ardı Edilenler', value: 'dismissed' }
    ]}
    activeValue={activeReportFilter}
    onSelect={(val) => (activeReportFilter = val)}
  />

  {#if totalPages > 1}
    <Pagination
      compact={true}
      page={currentPage}
      {totalPages}
      {totalItems}
      onPageChange={handlePageChange}
    />
  {/if}
</div>

<div id="complaint-list-container">
  {#if isLoading}
    <div class="stats-placeholder">
      <Loader size={48} />
    </div>
  {:else if errorMsg}
    <EmptyState statusCode={500} desc={errorMsg} />
  {:else if items.length === 0}
    <EmptyState
      iconName={'check'}
      title="Liste Boş"
      desc="Bu kategoride şu an işlem bekleyen öge bulunmuyor."
    />
  {:else}
    <div class="comment-list">
      {#each paginatedItems as item (item.id)}
        <article
          class="comment-card"
          data-id={item.id}
          animate:flip={{ duration: getDuration(250) }}
          in:fade={{ duration: getDuration(200) }}
          out:slide={{ duration: getDuration(200) }}
        >
          <header class="comment-card__header-group u-mb-md">
            <div class="comment-card__meta">
              {#if complaintTab === 'contact'}
                <strong class="u-text-base u-color-text">{item.email}</strong>
              {:else if item.reporter_username}
                <a
                  href="/biri/{encodeURIComponent(item.reporter_username)}"
                  class="u-text-base u-color-text u-font-bold u-link"
                >
                  {item.reporter_username}
                </a>
              {:else}
                <strong class="u-text-base u-color-text">
                  {item.reporter_id || 'Anonim'}
                </strong>
              {/if}
              <span class="u-color-muted u-text-sm">&middot;</span>
              <span class="comment-card__date u-text-sm u-color-muted"
                >{formatDate(item.created_at)}</span
              >
            </div>
            <div class="comment-card__meta u-mt-xs u-flex u-flex-align-center u-gap-xs">
              <span class="u-text-sm u-color-muted">#{item.id.toString().substring(0, 8)}</span>
              {#if complaintTab === 'contact'}
                <span class="badge badge--neutral">Kepçe</span>
              {/if}
            </div>
          </header>

          <div class="comment-card__body u-mb-md">
            {#if complaintTab === 'contact'}
              <div class="u-mb-xs">
                <strong>Kategori:</strong> <span class="u-color-text">{item.category}</span>
              </div>
              <div class="u-mb-xs">
                <strong>Konu:</strong> <span class="u-color-text">{item.subject}</span>
              </div>
              {#if item.page_url && (item.page_url.startsWith('https://') || item.page_url.startsWith('http://') || item.page_url.startsWith('/'))}
                <div class="u-mb-xs u-text-xs">
                  <strong>Sayfa:</strong>
                  <a
                    href={item.page_url}
                    target="_blank"
                    rel="noopener noreferrer"
                    class="u-link u-color-primary">{item.page_url}</a
                  >
                </div>
              {/if}
              <div class="u-mt-md">
                <strong>Mesaj:</strong>
                <p class="u-mt-xs">{item.message}</p>
              </div>

              {#if expandedReplies[item.id]}
                <div class="ticket-replies-box">
                  <strong class="u-text-xs u-color-muted u-mb-xs u-display-block"
                    >GÖNDERİLEN YANITLAR</strong
                  >
                  {#if expandedReplies[item.id].length === 0}
                    <p class="u-text-xs u-color-muted">Henüz bu mesaja yanıt gönderilmemiş.</p>
                  {:else}
                    {#each expandedReplies[item.id] as rep}
                      <div class="u-mb-sm u-pb-sm u-border-bottom">
                        <div class="u-flex u-flex-justify-between u-text-xs u-color-muted u-mb-xs">
                          <span>{rep.responder_username || 'Yönetici'}</span>
                          <span>{formatDate(rep.created_at)}</span>
                        </div>
                        <p class="u-text-sm u-color-text ticket-reply-body">{rep.reply_body}</p>
                      </div>
                    {/each}
                  {/if}
                </div>
              {/if}
            {:else}
              <div class="u-mb-xs">
                <strong>Tip:</strong>
                <span class="u-color-text">{typeLabels[item.type] || item.type}</span>
              </div>
              <div class="u-mb-xs">
                <strong>Hedef:</strong>
                {#if item.type === 'comment'}
                  {#if item.target_comment?.menu_id}
                    <a
                      href="/menu/{item.target_comment.menu_id}/{item.reported_comment_id}"
                      class="u-link u-color-primary"
                    >
                      Yorumu gör ({item.target_comment.author_username || 'Anonim'})
                    </a>
                    <span class="u-color-muted u-mx-xs">&middot;</span>
                  {/if}
                  <a
                    href="/moderasyon/yorumlar?ara={encodeURIComponent(
                      item.reported_comment_id || ''
                    )}"
                    class="u-link u-color-primary"
                  >
                    Yorumlar panelinde aç
                  </a>
                  {#if item.target_comment?.content}
                    <p class="u-mt-xs u-text-sm u-color-muted">"{item.target_comment.content}"</p>
                  {/if}
                {:else if item.type === 'user'}
                  {#if item.target_user?.username}
                    <a
                      href="/biri/{encodeURIComponent(item.target_user.username)}"
                      class="u-link u-color-primary"
                    >
                      {item.target_user.username}
                    </a>
                    <span class="u-color-muted u-mx-xs">&middot;</span>
                    <a
                      href="/moderasyon/denetim/kullanicilar?ara={encodeURIComponent(
                        item.target_user.username
                      )}"
                      class="u-link u-color-primary"
                    >
                      Kullanıcı panelinde aç
                    </a>
                  {:else}
                    Kullanıcı ID: {item.reported_user_id}
                  {/if}
                {:else if item.type === 'menu'}
                  {#if item.menu_id}
                    <a href={buildTabelaUrl(item, 'items')} class="u-link u-color-primary">
                      {#if item.target_menu?.city_name}
                        {item.target_menu.city_name} - {item.target_menu.serve_date} ({mealTypeLabel(
                          item.target_menu.meal_type
                        )}) düzenle
                      {:else}
                        Menü #{item.menu_id} düzenle
                      {/if}
                    </a>
                    <span class="u-color-muted u-mx-xs">&middot;</span>
                    <a href="/menu/{item.menu_id}" target="_blank" class="u-link u-color-muted">
                      Canlı menü
                    </a>
                  {:else}
                    Bilinmiyor
                  {/if}
                {:else if item.type === 'bot'}
                  {#if item.menu_id}
                    <a href={buildTabelaUrl(item, 'bot')} class="u-link u-color-primary">
                      {#if item.target_menu?.city_name}
                        {item.target_menu.city_name} - {item.target_menu.serve_date} ({mealTypeLabel(
                          item.target_menu.meal_type
                        )}) bot yorumunu düzenle
                      {:else}
                        Bot yorumu (Menü #{item.menu_id}) düzenle
                      {/if}
                    </a>
                    <span class="u-color-muted u-mx-xs">&middot;</span>
                    <a href="/menu/{item.menu_id}" target="_blank" class="u-link u-color-muted">
                      Canlı menü
                    </a>
                  {:else}
                    Bilinmiyor
                  {/if}
                {:else}
                  Bilinmiyor
                {/if}
              </div>
              <div class="u-mb-xs">
                <strong>Sebep:</strong> <span class="u-color-text">{item.reason}</span>
              </div>
              {#if item.description}
                <div class="u-mt-md">
                  <strong>Açıklama:</strong>
                  <p class="u-mt-xs">{item.description}</p>
                </div>
              {/if}
            {/if}
          </div>

          <footer class="comment-card__footer u-flex u-flex-wrap u-gap-xs">
            {#if complaintTab === 'contact'}
              <button class="btn btn--primary btn--squish" onclick={() => openReplyModal(item)}>
                {@html icon('send', 14)}
                E-posta ile Yanıtla
              </button>
              <button class="btn btn--secondary btn--squish" onclick={() => toggleReplies(item.id)}>
                {expandedReplies[item.id]
                  ? 'Yanıtları Gizle'
                  : loadingReplies[item.id]
                    ? 'Yükleniyor...'
                    : 'Yanıt Geçmişi'}
              </button>
            {/if}

            {#if activeReportFilter === 'pending'}
              <button
                class="btn btn--secondary btn--squish"
                onclick={() => changeReportStatus(item.id, 'dismissed', complaintTab === 'contact')}
                >Göz ardı et</button
              >
              <button
                class="btn btn--secondary btn--squish"
                onclick={() => changeReportStatus(item.id, 'resolved', complaintTab === 'contact')}
                >Çözüldü işaretle</button
              >
            {:else}
              <button
                class="btn btn--secondary btn--squish"
                onclick={() => changeReportStatus(item.id, 'pending', complaintTab === 'contact')}
                >Geri al (inceleniyor)</button
              >
              <button
                class="btn btn--danger btn--squish"
                onclick={() => deleteReportPrompt(item.id, complaintTab === 'contact')}
                >Kalıcı sil</button
              >
            {/if}
          </footer>
        </article>
      {/each}
    </div>

    {#if totalPages > 1}
      <Pagination page={currentPage} {totalPages} {totalItems} onPageChange={handlePageChange} />
    {/if}
  {/if}
</div>

{#if replyTarget}
  <Modal
    options={{ title: `${replyTarget.email} Yanıtla`, iconHtml: icon('send', 20) }}
    onClose={() => (replyTarget = null)}
  >
    {#snippet children()}
      <div class="u-mb-md">
        <p class="u-text-xs u-color-muted u-mb-sm">
          Konu: <strong>{replyTarget.subject}</strong>
        </p>
        <div class="u-mb-sm u-flex u-gap-xs u-flex-wrap">
          {#each REPLY_TEMPLATES as tpl}
            <button
              type="button"
              class="btn btn--secondary btn--sm btn--squish"
              onclick={() => (replyText = tpl.text)}
            >
              {tpl.label}
            </button>
          {/each}
        </div>
        <label for="reply-text-input" class="label u-text-xs">E-posta Yanıtı</label>
        <textarea
          id="reply-text-input"
          class="input u-width-full"
          rows="5"
          placeholder="Kullanıcıya iletilecek e-posta metnini yazınız..."
          bind:value={replyText}></textarea>
      </div>
    {/snippet}
    {#snippet footer()}
      <button
        type="button"
        class="btn btn--secondary"
        disabled={isSendingReply}
        onclick={() => (replyTarget = null)}
      >
        Vazgeç
      </button>
      <button
        type="button"
        class="btn btn--primary"
        disabled={isSendingReply}
        onclick={submitContactReply}
      >
        {isSendingReply ? 'Gönderiliyor...' : 'Gönder ve Çözüldü İşaretle'}
      </button>
    {/snippet}
  </Modal>
{/if}
