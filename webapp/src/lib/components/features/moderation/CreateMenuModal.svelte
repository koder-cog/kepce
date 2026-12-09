<script>
  import Modal from '#lib/components/ui/Modal.svelte';
  import { icon } from '#lib/components/ui/icons.js';
  import { api } from '#lib/api/index.js';
  import { showToast } from '#lib/components/ui/toast.js';

  let {
    isOpen = false,
    cities = [],
    defaultCitySlug = '',
    onClose = () => {},
    onCreated = () => {}
  } = $props();

  let cityId = $state(null);
  let serveDate = $state('');
  let mealType = $state('breakfast');
  let sourceType = $state('kepce-admin');
  let notice = $state('');
  let isCreating = $state(false);

  $effect(() => {
    if (!isOpen) return;
    const matched = defaultCitySlug ? cities.find((c) => c.slug === defaultCitySlug) : null;
    cityId = matched ? matched.id : cities[0]?.id || 1;
    serveDate = new Date().toISOString().split('T')[0];
    mealType = 'breakfast';
    sourceType = 'kepce-admin';
    notice = '';
  });

  async function submitCreate() {
    if (!cityId) return showToast('Lütfen bir şehir seçin', 'error');
    if (!serveDate) return showToast('Lütfen bir tarih seçin', 'error');
    if (!mealType) return showToast('Lütfen bir öğün seçin', 'error');

    isCreating = true;
    try {
      const createdMenu = await api.createMenu({
        city_id: parseInt(cityId, 10),
        serve_date: serveDate,
        meal_type: mealType,
        source_type: sourceType.trim() || 'kepce-admin',
        notice: notice.trim() || null
      });
      showToast('Menü başarıyla oluşturuldu');
      const createdCity = cities.find((c) => c.id === parseInt(cityId, 10));
      onClose();
      onCreated({
        createdMenu,
        citySlug: createdCity?.slug || null,
        serveDate
      });
    } catch (err) {
      showToast(err.message || 'Menü oluşturulamadı', 'error');
    } finally {
      isCreating = false;
    }
  }
</script>

{#if isOpen}
  <Modal options={{ title: 'Yeni Menü Oluştur', iconHtml: icon('calendar', 24) }} {onClose}>
    {#snippet children()}
      <div class="c-modal__form-group">
        <label for="new-menu-city" class="c-modal__label">Şehir</label>
        <select id="new-menu-city" class="c-modal__input" bind:value={cityId}>
          {#each cities as c}
            <option value={c.id}>{c.name}</option>
          {/each}
        </select>
      </div>

      <div class="c-modal__form-group">
        <label for="new-menu-date" class="c-modal__label">Tarih</label>
        <input id="new-menu-date" type="date" class="c-modal__input" bind:value={serveDate} />
      </div>

      <div class="c-modal__form-group">
        <label for="new-menu-meal" class="c-modal__label">Öğün</label>
        <select id="new-menu-meal" class="c-modal__input" bind:value={mealType}>
          <option value="breakfast">Kahvaltı</option>
          <option value="dinner">Akşam Yemeği</option>
        </select>
      </div>

      <div class="c-modal__form-group">
        <label for="new-menu-source" class="c-modal__label">Kaynak Türü</label>
        <input
          id="new-menu-source"
          type="text"
          class="c-modal__input"
          bind:value={sourceType}
          placeholder="kepce-admin"
        />
      </div>

      <div class="c-modal__form-group">
        <label for="new-menu-notice" class="c-modal__label"
          >Günün Uyarısı veya Notu - İsteğe Bağlı</label
        >
        <input
          id="new-menu-notice"
          type="text"
          class="c-modal__input"
          bind:value={notice}
          placeholder="Örn: Hafta sonu nöbetçi yurt"
        />
      </div>
    {/snippet}
    {#snippet footer()}
      <button
        type="button"
        class="btn btn--secondary btn--squish"
        disabled={isCreating}
        onclick={onClose}
      >
        İptal
      </button>
      <button
        type="button"
        class="btn btn--primary btn--squish"
        disabled={isCreating}
        onclick={submitCreate}
      >
        {isCreating ? 'Oluşturuluyor...' : 'Menü Oluştur'}
      </button>
    {/snippet}
  </Modal>
{/if}
