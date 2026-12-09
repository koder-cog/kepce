<script>
  import { onMount } from 'svelte';
  import { page } from '$app/stores';
  import { goto } from '$app/navigation';
  import { api } from '$lib/api/index.js';
  import EmptyState from '$lib/components/ui/EmptyState.svelte';
  import Loader from '$lib/components/ui/Loader.svelte';
  import Pagination from '$lib/components/ui/Pagination.svelte';
  import { icon } from '$lib/components/ui/icons.js';
  import Dropdown from '$lib/components/ui/Dropdown.svelte';
  import { showToast } from '$lib/components/ui/toast.js';
  import DishTable from '$lib/components/features/moderation/DishTable.svelte';
  import DishFormModal from '$lib/components/features/moderation/DishFormModal.svelte';
  import DishMergeModal from '$lib/components/features/moderation/DishMergeModal.svelte';
  import DishSplitDetachModal from '$lib/components/features/moderation/DishSplitDetachModal.svelte';
  import {
    DISH_CATEGORY_CONFIG,
    getDishCategoryLabel,
    getDishConstraintStyle
  } from '$lib/domain/menus/dishConfig.js';

  let searchQuery = $state('');
  let isLoading = $state(true);
  let errorMsg = $state(null);
  let sortState = $state({ column: 'usage', asc: false });
  let dishes = $state([]);
  let searchTimeout;
  let currentLoadToken = 0;

  let selectedDish = $state(null);
  let activeModal = $state(null); // 'info' | 'add' | 'edit' | 'merge' | 'detach' | 'split' | 'delete'
  let editDishState = $state({
    name: '',
    category: '',
    estimated_calories: null,
    is_celiac: false,
    is_vegan: false,
    is_vegetarian: false
  });
  let splitDelimiter = $state('/');
  let targetDishId = $state(null);
  let mergeTargetName = $state('');

  const limit = 20;
  let urlPage = $derived(parseInt($page.url.searchParams.get('sayfa') || '1', 10) || 1);
  let currentPage = $state(1);

  function getDishActions(dish) {
    const actions = [
      { label: 'Düzenle', onClick: () => openEditDish(dish) },
      { label: 'Başka Yemekle Birleştir', onClick: () => openMergeDish(dish) },
      {
        label: 'İsme göre böl',
        onClick: () => {
          selectedDish = dish;
          splitDelimiter = '/';
          activeModal = 'split';
        }
      }
    ];
    if (dish.aliases && dish.aliases.length > 0) {
      actions.push({
        label: 'Bağlantıları Ayır',
        onClick: () => {
          selectedDish = dish;
          activeModal = 'detach';
        }
      });
    }
    actions.push({
      label: 'Sil',
      variant: 'danger',
      onClick: () => {
        selectedDish = dish;
        activeModal = 'delete';
      }
    });
    return actions;
  }

  async function fetchDishes(query = '') {
    isLoading = true;
    errorMsg = null;
    dishes = [];
    const token = ++currentLoadToken;
    try {
      const data = await api.getDishStats(query);
      if (token !== currentLoadToken) return;
      dishes = data;
    } catch (err) {
      if (token !== currentLoadToken) return;
      errorMsg = err.message || 'Yemekler yüklenirken bir hata oluştu.';
    } finally {
      if (token === currentLoadToken) isLoading = false;
    }
  }

  onMount(() => {
    fetchDishes();
  });

  $effect(() => () => clearTimeout(searchTimeout));

  function handleSearchInput(e) {
    searchQuery = e.target.value;
    clearTimeout(searchTimeout);
    searchTimeout = setTimeout(() => fetchDishes(searchQuery.trim()), 300);
  }

  function handleSort(column) {
    if (sortState.column === column) sortState.asc = !sortState.asc;
    else {
      sortState.column = column;
      sortState.asc = true;
    }
  }

  let sortedDishes = $derived(
    [...dishes].sort((a, b) => {
      let valA, valB;
      if (sortState.column === 'name') {
        valA = a.name.toLocaleLowerCase('tr-TR');
        valB = b.name.toLocaleLowerCase('tr-TR');
      } else if (sortState.column === 'category') {
        valA = a.category || '';
        valB = b.category || '';
      } else {
        valA = a.usage_count;
        valB = b.usage_count;
      }
      if (valA < valB) return sortState.asc ? -1 : 1;
      if (valA > valB) return sortState.asc ? 1 : -1;
      return 0;
    })
  );

  let totalItems = $derived(sortedDishes.length);
  let totalPages = $derived(Math.ceil(totalItems / limit) || 1);

  $effect(() => {
    currentPage = Math.max(1, Math.min(urlPage, totalPages));
  });

  let paginatedDishes = $derived.by(() => {
    const start = (currentPage - 1) * limit;
    return sortedDishes.slice(start, start + limit);
  });

  function handlePageChange(newPage) {
    currentPage = newPage;
    const url = new URL(window.location.href);
    if (newPage > 1) url.searchParams.set('sayfa', String(newPage));
    else url.searchParams.delete('sayfa');
    goto(url.pathname + url.search, { keepFocus: true, noScroll: false });
  }

  function openAddDish() {
    selectedDish = null;
    editDishState = {
      name: searchQuery,
      category: '',
      estimated_calories: null,
      is_celiac: false,
      is_vegan: false,
      is_vegetarian: false
    };
    activeModal = 'add';
  }

  function openEditDish(dish) {
    selectedDish = dish;
    editDishState = {
      name: dish.name || '',
      category: dish.category || '',
      estimated_calories: dish.estimated_calories ?? null,
      is_celiac: dish.is_celiac ?? false,
      is_vegan: dish.is_vegan ?? false,
      is_vegetarian: dish.is_vegetarian ?? false
    };
    activeModal = 'edit';
  }

  function openMergeDish(dish) {
    selectedDish = dish;
    targetDishId = null;
    mergeTargetName = '';
    activeModal = 'merge';
  }

  async function submitDishForm() {
    if (activeModal === 'add') {
      if (!editDishState.name) return showToast('İsim zorunlu', 'error');
      try {
        await api.createDish({
          name: editDishState.name,
          category: editDishState.category || null,
          estimated_calories: editDishState.estimated_calories || null,
          is_celiac: editDishState.is_celiac,
          is_vegan: editDishState.is_vegan,
          is_vegetarian: editDishState.is_vegetarian
        });
        showToast('Yemek eklendi!');
        activeModal = null;
        fetchDishes(searchQuery.trim());
      } catch (err) {
        showToast(err.message, 'error');
      }
      return;
    }

    const payload = {};
    const newName = editDishState.name.trim();
    const newCategory = editDishState.category.trim();
    if (newName && newName !== selectedDish.name) payload.name = newName;
    if (newCategory !== (selectedDish.category || '')) payload.category = newCategory;
    if (editDishState.estimated_calories !== (selectedDish.estimated_calories ?? null)) {
      payload.estimated_calories = editDishState.estimated_calories || null;
    }
    if (editDishState.is_celiac !== (selectedDish.is_celiac ?? false)) {
      payload.is_celiac = editDishState.is_celiac;
    }
    if (editDishState.is_vegan !== (selectedDish.is_vegan ?? false)) {
      payload.is_vegan = editDishState.is_vegan;
    }
    if (editDishState.is_vegetarian !== (selectedDish.is_vegetarian ?? false)) {
      payload.is_vegetarian = editDishState.is_vegetarian;
    }

    if (Object.keys(payload).length === 0) {
      activeModal = null;
      return;
    }

    try {
      const res = await api.updateDish(selectedDish.id, payload);
      if (res && res.error_code === 'DUPLICATE_NAME') {
        showToast(`Bu isimde bir yemek zaten var (#${res.existing_dish.id}). Birleştirmeyi dene.`);
      } else {
        showToast('Yemek güncellendi!');
        activeModal = null;
        fetchDishes(searchQuery.trim());
      }
    } catch (err) {
      if (err.message?.includes('ix_dishes_name')) {
        showToast('Aynı isimde iki yemek olamaz. Birleşim önerilir.', 'error');
      } else {
        showToast(err.message, 'error');
      }
    }
  }

  async function submitMerge() {
    if (!targetDishId) return showToast('Lütfen hedef yemeği seçin!', 'error');
    if (targetDishId === selectedDish.id) {
      return showToast('Bir yemeği kendisiyle birleştiremezsiniz.', 'error');
    }
    try {
      await api.mergeDishes(selectedDish.id, targetDishId);
      showToast('Yemekler başarıyla birleştirildi!');
      activeModal = null;
      fetchDishes(searchQuery.trim());
    } catch (err) {
      showToast(err.message, 'error');
    }
  }

  async function submitDetachAlias(aliasId, aliasName) {
    if (!confirm(`'${aliasName}' adlı yemeği ayırmak istediğinize emin misiniz?`)) return;
    try {
      await api.detachDish(aliasId);
      showToast('Yemek başarıyla ayrıldı!');
      selectedDish.aliases = selectedDish.aliases.filter((a) => a.id !== aliasId);
      if (selectedDish.aliases.length === 0) activeModal = null;
      fetchDishes(searchQuery.trim());
    } catch (err) {
      showToast(err.message, 'error');
    }
  }

  async function submitSplitString() {
    try {
      await api.splitDish(selectedDish.id, splitDelimiter || '/');
      showToast('Yemek başarıyla bölündü!');
      activeModal = null;
      fetchDishes(searchQuery.trim());
    } catch (err) {
      showToast(err.message, 'error');
    }
  }

  async function submitDeleteDish() {
    try {
      await api.deleteDish(selectedDish.id);
      showToast('Yemek başarıyla silindi.', 'success');
      activeModal = null;
      fetchDishes(searchQuery.trim());
    } catch (err) {
      showToast('Silinemedi: ' + err.message, 'error');
    }
  }
</script>

<svelte:head>
  <title>Yemek - Moderasyon - Kepçe</title>
</svelte:head>

<div class="u-flex u-items-center u-justify-between u-mb-md u-gap-md">
  <div class="admin-search-bar u-flex-grow">
    <span class="admin-search-bar__icon">{@html icon('search', 16)}</span>
    <input
      type="text"
      class="admin-search-bar__input"
      placeholder="Yemek ismi ara (örn: Pilav, Tavuk...)"
      autocomplete="off"
      value={searchQuery}
      oninput={handleSearchInput}
    />
  </div>
  {#if totalPages > 1}
    <Pagination
      compact={true}
      page={currentPage}
      {totalPages}
      {totalItems}
      onPageChange={handlePageChange}
    />
  {/if}
  <button class="btn btn--primary u-flex-shrink-0 btn-admin-top-action" onclick={openAddDish}>
    <span class="u-hidden-mobile">Yemek ekle</span>
    <span class="u-hidden-desktop">{@html icon('plus', 16)}</span>
  </button>
</div>

<div class="u-hidden-desktop u-mb-lg u-gap-sm u-items-center">
  <div class="u-flex-grow mobile-sort-dropdown">
    <Dropdown
      options={[
        { label: 'Yemek ismine Göre', value: 'name' },
        { label: 'Kategoriye Göre', value: 'category' },
        { label: 'Kullanıma Göre', value: 'usage' }
      ]}
      bind:value={sortState.column}
    />
  </div>
  <button
    class="btn btn--secondary btn--icon-only u-flex-shrink-0 btn-admin-sort"
    onclick={() => (sortState.asc = !sortState.asc)}
  >
    {@html icon(sortState.asc ? 'chevronUp' : 'chevronDown', 16)}
  </button>
</div>

<div id="dish-list-container">
  {#if isLoading}
    <div class="stats-placeholder"><Loader size={48} /></div>
  {:else if errorMsg}
    <EmptyState statusCode={500} desc={errorMsg} />
  {:else if dishes.length === 0}
    <EmptyState
      iconName={'ghost'}
      title={'Sonuç Yok'}
      desc={'Böyle bir yemek bulamadık. Yanlış mı yazdın?'}
    />
  {:else}
    <DishTable
      dishes={paginatedDishes}
      {sortState}
      getCategoryLabel={getDishCategoryLabel}
      getConstraintStyle={getDishConstraintStyle}
      {getDishActions}
      onSort={handleSort}
      onInfo={(dish) => {
        selectedDish = dish;
        activeModal = 'info';
      }}
    />

    {#if totalPages > 1}
      <Pagination page={currentPage} {totalPages} {totalItems} onPageChange={handlePageChange} />
    {/if}
  {/if}
</div>

<DishFormModal
  mode={activeModal === 'add' || activeModal === 'edit' ? activeModal : null}
  bind:dishState={editDishState}
  categoryConfig={DISH_CATEGORY_CONFIG}
  onClose={() => (activeModal = null)}
  onSubmit={submitDishForm}
/>

<DishMergeModal
  isOpen={activeModal === 'merge'}
  {selectedDish}
  bind:targetDishId
  bind:mergeTargetName
  getCategoryLabel={getDishCategoryLabel}
  onClose={() => (activeModal = null)}
  onSubmit={submitMerge}
/>

<DishSplitDetachModal
  activeModal={activeModal === 'info' ||
  activeModal === 'detach' ||
  activeModal === 'split' ||
  activeModal === 'delete'
    ? activeModal
    : null}
  {selectedDish}
  bind:splitDelimiter
  getCategoryLabel={getDishCategoryLabel}
  getConstraintStyle={getDishConstraintStyle}
  onClose={() => (activeModal = null)}
  onDetach={submitDetachAlias}
  onSplit={submitSplitString}
  onDelete={submitDeleteDish}
/>
