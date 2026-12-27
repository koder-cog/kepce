<script>
  import Modal from '#lib/components/ui/Modal.svelte';
  import { api } from '#lib/api/index.js';

  let {
    isOpen = false,
    selectedDish = null,
    targetDishId = $bindable(null),
    mergeTargetName = $bindable(''),
    getCategoryLabel = () => '',
    onClose = () => {},
    onSubmit = () => {}
  } = $props();

  let mergeSearchQuery = $state('');
  let mergeSearchResults = $state([]);
  let mergeSearchTimeout;
  let searchToken = 0;

  $effect(() => {
    if (!isOpen) {
      clearTimeout(mergeSearchTimeout);
      mergeSearchQuery = '';
      mergeSearchResults = [];
    }
    return () => clearTimeout(mergeSearchTimeout);
  });

  function handleSearchInput(e) {
    mergeSearchQuery = e.target.value;
    clearTimeout(mergeSearchTimeout);
    mergeSearchTimeout = setTimeout(async () => {
      const query = mergeSearchQuery.trim();
      if (!query || !selectedDish) {
        mergeSearchResults = [];
        return;
      }
      const token = ++searchToken;
      try {
        const results = await api.getDishStats(query);
        if (token !== searchToken) return;
        mergeSearchResults = results.filter((d) => d.id !== selectedDish.id);
      } catch (err) {
        console.error(err);
      }
    }, 300);
  }

  function selectTarget(id, name) {
    targetDishId = id;
    mergeTargetName = name;
    mergeSearchQuery = '';
    mergeSearchResults = [];
  }
</script>

{#if isOpen}
  <Modal options={{ title: 'Yemek Birleştir' }} {onClose}>
    {#snippet children()}
      {#if selectedDish}
        <p class="u-mb-md u-text-sm">
          <strong>{selectedDish.name}</strong> yemeğini hedef yemeğe aktarıp birleştireceksiniz.
        </p>

        {#if !targetDishId}
          <div class="c-modal__form-group" id="merge-search-group">
            <label for="merge-search-input" class="c-modal__label">Hedef yemeği ara</label>
            <div class="admin-search-wrapper">
              <input
                id="merge-search-input"
                type="text"
                class="c-modal__input"
                value={mergeSearchQuery}
                oninput={handleSearchInput}
                placeholder="Hedef yemek ismi yaz..."
              />
            </div>
            {#if mergeSearchResults.length > 0}
              <div class="c-boxed-list admin-modal-search-results">
                {#each mergeSearchResults as d (d.id)}
                  <div class="c-list-row c-list-row--regular">
                    <div class="c-list-row__content">
                      <span class="c-list-row__title">{d.name}</span>
                      <span class="c-list-row__desc">
                        ID: {d.id} | {getCategoryLabel(d.category)}
                      </span>
                    </div>
                    <div class="c-list-row__actions">
                      <button
                        type="button"
                        class="btn btn--xs btn--primary btn--squish"
                        onclick={() => selectTarget(d.id, d.name)}
                      >
                        Seç
                      </button>
                    </div>
                  </div>
                {/each}
              </div>
            {/if}
          </div>
        {:else}
          <div id="merge-target-selection" class="u-mt-md">
            <div class="c-modal__label">Seçilen hedef yemek</div>
            <div class="admin-selected-dishes-box">
              <div class="chip active u-m-0">
                <span>{mergeTargetName}</span>
                <button
                  type="button"
                  class="remove-dish u-cursor-pointer u-ml-xs u-bg-transparent u-border-none"
                  onclick={() => {
                    targetDishId = null;
                    mergeTargetName = '';
                  }}
                  aria-label="Seçimi kaldır"
                >
                  ×
                </button>
              </div>
            </div>
            <p class="u-mt-md u-text-xs u-color-negative">
              DİKKAT: Bu işlem geri alınamaz. "<strong>{selectedDish.name}</strong>" silinecek ve
              tüm kullanım istatistikleri hedef yemeğe aktarılacak.
            </p>
          </div>
        {/if}
      {/if}
    {/snippet}
    {#snippet footer()}
      <button type="button" class="btn btn--secondary" onclick={onClose}>İptal</button>
      <button type="button" class="btn btn--danger" disabled={!targetDishId} onclick={onSubmit}>
        Birleştir
      </button>
    {/snippet}
  </Modal>
{/if}
