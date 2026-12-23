<script>
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { api } from '#lib/api/index.js';
  import { getCitiesData } from '#lib/stores/city.svelte.js';
  import EmptyState from '#lib/components/ui/EmptyState.svelte';
  import Loader from '#lib/components/ui/Loader.svelte';
  import FilterBar from '#lib/components/ui/FilterBar.svelte';
  import { icon } from '#lib/components/ui/icons.js';
  import { showToast } from '#lib/components/ui/toast.js';
  import Modal from '#lib/components/ui/Modal.svelte';
  import Dropdown from '#lib/components/ui/Dropdown.svelte';
  import MenuTableGroup from '#lib/components/features/moderation/MenuTableGroup.svelte';
  import MenuEditorModal from '#lib/components/features/moderation/MenuEditorModal.svelte';
  import CreateMenuModal from '#lib/components/features/moderation/CreateMenuModal.svelte';
  import { TURKISH_MONTHS as MONTHS_TR } from '#lib/utils/turkish.js';
  import {
    groupMenusByCityMonth,
    sortGroupedMenus,
    sliceDisplayedMenus
  } from '#lib/domain/menus/menuSlots.js';

  let cities = $state([]);
  let menuCityFilter = $state('');
  let menuYearFilter = $state(new Date().getFullYear().toString());
  let menuMonthFilter = $state((new Date().getMonth() + 1).toString().padStart(2, '0'));
  let menuStatusFilter = $state('');
  let displayLimit = $state(10);

  let isLoading = $state(true);
  let groupedMenus = $state({});
  let errorMsg = $state(null);
  let currentLoadToken = 0;

  let editMenuTarget = $state(null);
  let editBotTarget = $state(null);
  let editBotCommentText = $state('');
  let isCreateMenuModalOpen = $state(false);
  let isBulkProcessing = $state(false);
  let selectedMenuIds = $state(new Set());
  let focusedDate = $state('');
  let focusedMenuId = $state(null);
  let pendingFocusMode = $state('');

  function extractBotCommentText(raw) {
    if (!raw) return '';
    try {
      const trimmed = String(raw).trim();
      if (trimmed.startsWith('{')) {
        const parsed = JSON.parse(trimmed);
        if (typeof parsed.yorum === 'string') return parsed.yorum;
      }
    } catch {}
    return String(raw);
  }

  const currentYear = new Date().getFullYear();
  const yearOptions = [
    { label: 'Tümü', value: '' },
    { label: (currentYear - 1).toString(), value: (currentYear - 1).toString() },
    { label: currentYear.toString(), value: currentYear.toString() },
    { label: (currentYear + 1).toString(), value: (currentYear + 1).toString() }
  ];

  const statusOptions = [
    { label: 'Tümü', value: '' },
    { label: 'Bekleyenler', value: 'pending' },
    { label: 'Onaylananlar', value: 'approved' },
    { label: 'Reddedilenler', value: 'rejected' }
  ];

  let sortedGroupedMenus = $derived(sortGroupedMenus(groupedMenus));
  let totalMonthsCount = $derived(
    sortedGroupedMenus.reduce((acc, cityGroup) => acc + cityGroup.months.length, 0)
  );
  let displayedMenus = $derived(sliceDisplayedMenus(sortedGroupedMenus, displayLimit));

  onMount(async () => {
    try {
      cities = await getCitiesData();
    } catch (err) {
      console.error(err);
    }

    const pCity = page.url.searchParams.get('sehir');
    const pGun = page.url.searchParams.get('gun') || page.url.searchParams.get('tarih');
    const pMenuId = parseInt(page.url.searchParams.get('menu_id') || '', 10);
    const pOdak = page.url.searchParams.get('odak') || '';
    if (pCity) menuCityFilter = pCity;
    if (pGun && /^\d{4}-\d{2}/.test(pGun)) {
      const parts = pGun.split('-');
      menuYearFilter = parts[0];
      menuMonthFilter = parts[1];
      if (/^\d{4}-\d{2}-\d{2}$/.test(pGun)) focusedDate = pGun;
    }
    if (!Number.isNaN(pMenuId) && pMenuId > 0) focusedMenuId = pMenuId;
    if (pOdak === 'bot' || pOdak === 'items') pendingFocusMode = pOdak;

    fetchMenus();
  });

  async function fetchMenus() {
    isLoading = true;
    errorMsg = null;
    groupedMenus = {};

    let monthFilterStr = '';
    const token = ++currentLoadToken;
    if (menuYearFilter && menuMonthFilter) {
      monthFilterStr = `${menuYearFilter}-${menuMonthFilter}`;
    } else if (menuYearFilter) {
      monthFilterStr = menuYearFilter;
    }

    try {
      const menus = await api.getMenus(menuStatusFilter, menuCityFilter, monthFilterStr);
      if (token !== currentLoadToken) return;
      displayLimit = 10;
      if (menus.length > 0) {
        groupedMenus = groupMenusByCityMonth(menus);
        if (focusedMenuId && pendingFocusMode) {
          const target = menus.find((m) => m.id === focusedMenuId);
          if (target) {
            if (pendingFocusMode === 'bot') {
              editBotTarget = target;
              editBotCommentText = extractBotCommentText(target.bot_commentary);
            } else if (pendingFocusMode === 'items') {
              editMenuTarget = target;
            }
          }
          pendingFocusMode = '';
        }
      }
    } catch (err) {
      if (token !== currentLoadToken) return;
      errorMsg = err.message || 'Menüler yüklenirken bir hata oluştu.';
    } finally {
      if (token === currentLoadToken) isLoading = false;
    }
  }

  async function saveBotComment() {
    try {
      await api.updateMenuCommentary(editBotTarget.id, editBotCommentText.trim());
      showToast('Bot yorumu başarıyla güncellendi!');
      editBotTarget = null;
      fetchMenus();
    } catch (err) {
      showToast(err.message, 'error');
    }
  }

  function toggleSelectMenu(id) {
    const next = new Set(selectedMenuIds);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    selectedMenuIds = next;
  }

  function toggleSelectAllMonth(menus) {
    const allSelected = menus.length > 0 && menus.every((m) => selectedMenuIds.has(m.id));
    const next = new Set(selectedMenuIds);
    menus.forEach((m) => (allSelected ? next.delete(m.id) : next.add(m.id)));
    selectedMenuIds = next;
  }

  async function runBulkStatus(menusToUpdate, status, emptyMessage, confirmPrompt) {
    if (menusToUpdate.length === 0) {
      if (emptyMessage) showToast(emptyMessage);
      return;
    }
    if (confirmPrompt && !confirm(confirmPrompt)) return;

    isBulkProcessing = true;
    try {
      const res = await api.bulkUpdateMenuStatus(
        menusToUpdate.map((m) => m.id),
        status
      );
      showToast(
        `${res.updated_count} menü ${status === 'approved' ? 'onaylandı' : 'reddedildi'}.`,
        status === 'rejected' ? 'danger' : 'success'
      );
      const next = new Set(selectedMenuIds);
      menusToUpdate.forEach((m) => next.delete(m.id));
      selectedMenuIds = next;
      fetchMenus();
    } catch (err) {
      showToast(err.message, 'error');
    } finally {
      isBulkProcessing = false;
    }
  }

  async function changeSingleStatus(id, status) {
    try {
      if (status === 'approved') await api.approveMenu(id);
      else await api.rejectMenu(id);
      showToast(
        status === 'approved' ? 'Menü onaylandı!' : 'Menü reddedildi.',
        status === 'rejected' ? 'danger' : 'success'
      );
      fetchMenus();
    } catch (err) {
      showToast(err.message, 'error');
    }
  }

  async function handleMenuCreated({ createdMenu, citySlug, serveDate }) {
    if (citySlug) menuCityFilter = citySlug;
    const [year, month] = serveDate.split('-');
    menuYearFilter = year;
    menuMonthFilter = month;
    await fetchMenus();
    if (createdMenu?.id) editMenuTarget = createdMenu;
  }
</script>

<svelte:head>
  <title>Menü Tabela Yönetimi - Moderasyon - Kepçe</title>
</svelte:head>

<div class="admin-filter-bar u-mb-md">
  <div class="admin-filter-grid-4">
    <div class="admin-filter-group">
      <span class="admin-filter-label">Şehir</span>
      <Dropdown
        options={[
          { label: 'Tümü', value: '' },
          ...cities.map((c) => ({ label: c.name, value: c.slug }))
        ]}
        bind:value={menuCityFilter}
        onChange={fetchMenus}
      />
    </div>
    <div class="admin-filter-group">
      <span class="admin-filter-label">Yıl</span>
      <Dropdown options={yearOptions} bind:value={menuYearFilter} onChange={fetchMenus} />
    </div>
    <div class="admin-filter-group">
      <span class="admin-filter-label">Ay</span>
      <Dropdown
        options={[
          { label: 'Tümü', value: '' },
          ...MONTHS_TR.map((m, i) => ({ label: m, value: (i + 1).toString().padStart(2, '0') }))
        ]}
        bind:value={menuMonthFilter}
        onChange={fetchMenus}
      />
    </div>
  </div>

  <button
    type="button"
    class="btn btn--primary btn--squish u-flex-shrink-0"
    onclick={() => (isCreateMenuModalOpen = true)}
  >
    <span class="u-hidden-mobile">Yeni Menü Ekle</span>
    <span class="u-hidden-desktop">{@html icon('plus', 16)}</span>
  </button>
</div>

<div class="u-mb-md">
  <FilterBar
    items={statusOptions}
    activeValue={menuStatusFilter}
    onSelect={(val) => {
      menuStatusFilter = val;
      fetchMenus();
    }}
  />
</div>

<div id="menu-list-container" class="u-mt-lg">
  {#if isLoading}
    <div class="stats-placeholder"><Loader size={48} /></div>
  {:else if errorMsg}
    <EmptyState statusCode={500} desc={errorMsg} />
  {:else if Object.keys(groupedMenus).length === 0}
    <EmptyState
      iconName={'calendar'}
      title={'Kayıt Bulunamadı'}
      desc={'Seçilen filtrelere uygun menü bulunamadı.'}
    />
  {:else}
    {#each displayedMenus as { city, months } (city)}
      <div class="u-mb-xl">
        <h3 class="u-mb-md">{city}</h3>
        {#each months as { monthKey, monthName, menus } (monthKey)}
          <MenuTableGroup
            {monthName}
            {menus}
            monthsTR={MONTHS_TR}
            {selectedMenuIds}
            {isBulkProcessing}
            {focusedDate}
            {focusedMenuId}
            onToggleSelectMenu={toggleSelectMenu}
            onToggleSelectAllMonth={toggleSelectAllMonth}
            onBulkStatus={runBulkStatus}
            onEditItems={(menu) => (editMenuTarget = menu)}
            onEditBot={(menu) => {
              editBotTarget = menu;
              editBotCommentText = extractBotCommentText(menu.bot_commentary);
            }}
            onSingleStatus={changeSingleStatus}
          />
        {/each}
      </div>
    {/each}

    {#if displayLimit < totalMonthsCount}
      <div class="u-text-center u-mt-xl u-mb-xl">
        <button class="btn btn--secondary" onclick={() => (displayLimit += 10)}>
          Daha Fazla Göster
        </button>
      </div>
    {/if}
  {/if}
</div>

<MenuEditorModal
  menu={editMenuTarget}
  onClose={() => (editMenuTarget = null)}
  onSaved={fetchMenus}
/>

{#if editBotTarget}
  <Modal
    options={{ title: 'Bot yorumunu Düzenle', iconHtml: icon('bot', 24) }}
    onClose={() => (editBotTarget = null)}
  >
    {#snippet children()}
      <div class="c-modal__form-group">
        <label for="bot-comment" class="c-modal__label">Kepçe Bot yorumu</label>
        <textarea
          id="bot-comment"
          class="c-modal__input"
          rows="5"
          placeholder="Kepçe Bot bu menü için ne desin?"
          bind:value={editBotCommentText}></textarea>
      </div>
    {/snippet}
    {#snippet footer()}
      <button class="btn btn--secondary" onclick={() => (editBotTarget = null)}>İptal</button>
      <button class="btn btn--primary" onclick={saveBotComment}>Kaydet</button>
    {/snippet}
  </Modal>
{/if}

<CreateMenuModal
  isOpen={isCreateMenuModalOpen}
  {cities}
  defaultCitySlug={menuCityFilter}
  onClose={() => (isCreateMenuModalOpen = false)}
  onCreated={handleMenuCreated}
/>
