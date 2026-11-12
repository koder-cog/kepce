<script>
  import '@/styles/pages/_content.css';
  import { globalState, authActions } from '$lib/stores/appState.svelte.js';

  import { API_BASE } from '$lib/api/client.js';
  import { icon } from '$lib/components/ui/icons.js';
  import { getCurrentCity } from '$lib/stores/city.svelte.js';
  import { showToast } from '$lib/components/ui/toast.js';
  import EmptyState from '$lib/components/ui/EmptyState.svelte';
  import { initCharCounter } from '$lib/utils/charCounter.js';
  import { onMount } from 'svelte';
  import { slide } from 'svelte/transition';
  import { getDuration } from '$lib/dom/motion.js';
  import Dropdown from '$lib/components/ui/Dropdown.svelte';
  import Modal from '$lib/components/ui/Modal.svelte';
  import { CITY_MAP } from '$lib/utils/turkish.js';
  import Seo from '$lib/components/ui/Seo.svelte';

  const MAX_FILES = 5;
  const ALLOWED_EXTENSIONS = ['xlsx', 'xls', 'pdf', 'png', 'jpg', 'jpeg', 'webp'];
  const IMAGE_EXTENSIONS = ['png', 'jpg', 'jpeg', 'webp'];
  const FILE_HINT = `${ALLOWED_EXTENSIONS.map((e) => `.${e}`).join(', ')} (Parça başı maks 10MB)`;
  const ACCEPT_ATTRIBUTE = `${ALLOWED_EXTENSIONS.map((e) => `.${e}`).join(',')},image/*`;

  let user = $derived(globalState?.user);
  let isAdmin = $derived(globalState?.isModerator || user?.role === 'admin' || user?.is_admin);

  let selectedCity = $state(getCurrentCity() || 'istanbul');
  let selectedFiles = $state([]);
  let notes = $state('');
  let onBehalfOf = $state('');

  let hasImageFile = $derived(
    selectedFiles.some((f) => {
      const ext = f.name.split('.').pop()?.toLowerCase();
      return (f.type && f.type.startsWith('image/')) || (ext && IMAGE_EXTENSIONS.includes(ext));
    })
  );

  let isSubmitting = $state(false);
  let isSuccess = $state(false);
  let submitError = $state(null);
  let showEmailFallbackModal = $state(false);
  let photoDisclaimerAccepted = $state(false);

  let hasCityError = $state(false);
  let hasFileError = $state(false);

  let isDragOver = $state(false);

  let fileInput = $state();
  let notesTextarea = $state();

  let cityOptions = Object.entries(CITY_MAP)
    .map(([slug, name]) => ({ value: slug, label: name }))
    .sort((a, b) => a.label.localeCompare(b.label, 'tr'));

  onMount(() => {
    if (notesTextarea) {
      initCharCounter(notesTextarea);
    }
  });

  function handleFileSelect(files) {
    const fileArray = Array.from(files);

    if (selectedFiles.length + fileArray.length > MAX_FILES) {
      showToast(`En fazla ${MAX_FILES} dosya gönderebilirsin.`, 'error');
      return;
    }

    for (const file of fileArray) {
      const ext = file.name.split('.').pop().toLowerCase();
      if (!ALLOWED_EXTENSIONS.includes(ext)) {
        showToast(`${file.name}: Geçersiz format.`, 'error');
        continue;
      }
      if (file.size > 10 * 1024 * 1024) {
        showToast(`${file.name}: Dosya çok büyük (Maks 10MB).`, 'error');
        continue;
      }

      if (!selectedFiles.some((f) => f.name === file.name && f.size === file.size)) {
        selectedFiles = [...selectedFiles, file];
      }
    }

    if (selectedFiles.length > 0) {
      hasFileError = false;
    }
  }

  function handleFileRemove(fileToRemove) {
    selectedFiles = selectedFiles.filter((f) => f !== fileToRemove);
  }

  function handleDragOver(e) {
    e.preventDefault();
    isDragOver = true;
  }

  function handleDragLeave() {
    isDragOver = false;
  }

  function handleDrop(e) {
    e.preventDefault();
    isDragOver = false;
    handleFileSelect(e.dataTransfer.files);
  }

  async function handleSubmit(e) {
    e.preventDefault();

    submitError = null;
    hasCityError = false;
    hasFileError = false;

    let error = false;
    if (!selectedCity) {
      hasCityError = true;
      error = true;
    }
    if (!selectedFiles.length) {
      hasFileError = true;
      error = true;
    }

    if (error) return;

    if (hasImageFile && !photoDisclaimerAccepted) {
      showToast('Lütfen fotoğraf onay kutusunu işaretleyiniz.', 'warning');
      return;
    }

    isSubmitting = true;

    try {
      const formData = new FormData();
      formData.append('city_slug', selectedCity);

      if (notes.trim()) {
        formData.append('notes', notes.trim());
      }

      if (isAdmin && onBehalfOf.trim()) {
        formData.append('on_behalf_of', onBehalfOf.trim());
      }

      for (const file of selectedFiles) {
        formData.append('files', file);
      }

      const res = await fetch(`${API_BASE}/ingestion/submit`, {
        method: 'POST',
        credentials: 'include',
        body: formData
      });

      if (!res.ok) {
        const body = await res.text().catch(() => '');
        let errMsg;
        try {
          const parsed = JSON.parse(body);
          errMsg = parsed.error || parsed.detail || parsed.message;
        } catch (_) {}
        throw new Error(errMsg || body || `Hata oluştu (Durum: ${res.status})`);
      }

      isSuccess = true;
    } catch (err) {
      submitError = err.message || 'Bir hata oluştu.';
      showToast(submitError, { type: 'error' });
    } finally {
      isSubmitting = false;
    }
  }
</script>

<Seo
  title="Menü Gönder | Kepçe"
  description="Yurdunun yemek listesini paylaş, diğer öğrenciler de menüden haberdar olsun."
  image="https://kepce.org/api/v1/public/og/page/menu-gonder"
/>

{#if isSuccess}
  <div class="content-page__body contribution-page-body">
    <EmptyState
      iconName={'check'}
      title={'Gönderim Başarılı'}
      desc={'Gönderdiğin dosya incelenip kısa sürede sisteme işlenecektir. Katkın için teşekkürler!'}
    >
      <a href="/" data-link class="btn btn--primary">Ana sayfaya dön</a>
    </EmptyState>
  </div>
{:else}
  <div class="content-page__header contribution-header">
    <h1 class="content-page__title">Menü Gönder</h1>
    <div class="content-page__date">
      {#if user}
        Yurdunun yemek listesini paylaş, diğer öğrenciler de menüden haberdar olsun.
      {:else}
        <span class="u-color-disclaimer u-font-bold"
          >Giriş yapmadığın için bu katkı veri tabanına anonim olarak iletilecektir.</span
        >
      {/if}
    </div>

    <div class="form-footer-hint">
      <span class="form-required-mark">*</span>: Zorunlu
    </div>
  </div>

  <div class="content-page__body contribution-page-body">
    <form class="card contribution-form" onsubmit={handleSubmit}>
      <div
        class="form-group {hasCityError ? 'form-group--error' : ''}"
        data-error={hasCityError ? 'Lütfen bir şehir seçiniz.' : ''}
      >
        <label class="form-label" for="city-select"
          >Şehir <span class="form-required-mark">*</span></label
        >
        <Dropdown options={cityOptions} bind:value={selectedCity} placeholder="Şehir seçiniz" />
      </div>

      <div
        class="form-group {hasFileError ? 'form-group--error' : ''}"
        data-error={hasFileError ? 'Lütfen en az bir dosya yükleyiniz.' : ''}
      >
        <label class="form-label" for="file-input"
          >Menü Dosyası <span class="form-required-mark">*</span></label
        >

        <div class="status-card--notice u-flex-align-start u-mb-sm">
          <span class="status-card__notice-icon u-mt-xs">{@html icon('info', 20)}</span>
          <div class="status-card__notice-text u-flex u-flex-column u-flex-gap-md">
            <div class="u-mb-xs">Fotoğraf çekerken dikkat edilecekler:</div>
            <div class="u-text-xs u-flex u-flex-column u-flex-gap-xs u-mb-xs">
              <div>
                1. Flaş açmayın, panodaki cam veya poşet dosya parlayınca yazılar siliniyor.
              </div>
              <div>
                2. Koridoru veya masayı değil tabloyu çekin, kenardaki sütunları da dışarıda
                bırakmayın.
              </div>
              <div>
                3. Yandan değil, tablonun tam karşısına geçip dik açıyla çekin ki yazılar
                bulanıklaşmasın.
              </div>
              <div>4. Tost makinesi kalitesinde olmayan fotoğraflar önceliğimizdir.</div>
            </div>
            <div class="u-text-xs">İşlenemeyen piksel yığınlarından sorumlu değiliz.</div>
          </div>
        </div>

        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="file-drop-zone {isDragOver
            ? 'u-border-primary'
            : selectedFiles.length > 0
              ? 'u-border-accent-primary'
              : ''}"
          role="button"
          tabindex="0"
          onclick={() => fileInput.click()}
          onkeydown={(e) => {
            if (e.key === 'Enter' || e.key === ' ') {
              e.preventDefault();
              fileInput.click();
            }
          }}
          ondragover={handleDragOver}
          ondragleave={handleDragLeave}
          ondrop={handleDrop}
        >
          <div class="file-drop-zone__icon u-mb-sm">
            {@html icon('upload', 32)}
          </div>
          <div class="u-text-sm u-font-bold">Dosyayı buraya fırlat veya tıkla seç</div>
          <div class="u-text-xs u-color-muted u-mt-xs">
            {FILE_HINT}
          </div>
          <input
            type="file"
            id="file-input"
            aria-label="Menü Dosyası"
            bind:this={fileInput}
            accept={ACCEPT_ATTRIBUTE}
            class="u-hidden"
            multiple
            onchange={(e) => handleFileSelect(e.target.files)}
          />
        </div>

        <div class="c-file-list u-mt-xs">
          {#each selectedFiles as file (file.name + '-' + file.size)}
            <div class="c-file-item" transition:slide={{ duration: getDuration(200) }}>
              <div class="c-file-item__info">
                <div class="c-file-item__icon">
                  {@html icon('attach', 16)}
                </div>
                <span class="c-file-item__name">{file.name}</span>
              </div>
              <button
                type="button"
                class="c-file-item__remove"
                title="Kaldır"
                onclick={(e) => {
                  e.stopPropagation();
                  handleFileRemove(file);
                }}
              >
                {@html icon('close', 14)}
              </button>
            </div>
          {/each}
        </div>
      </div>

      <div class="form-group">
        <label class="form-label" for="notes-textarea">Notlar / Açıklama</label>
        <textarea
          bind:this={notesTextarea}
          bind:value={notes}
          id="notes-textarea"
          name="notes"
          placeholder="Varsa menünün ait olduğu yurt, blok veya eklemek istediğin detaylar..."
          rows="4"
          maxlength="1024"
          class="contribution-notes-area"></textarea>
      </div>

      {#if isAdmin}
        <div class="form-group">
          <label class="form-label" for="on-behalf-of-input"
            >Kullanıcı Adına Gönder - Yönetici</label
          >
          <input
            type="text"
            id="on-behalf-of-input"
            name="on_behalf_of"
            placeholder=" "
            bind:value={onBehalfOf}
          />
          <div class="form-help">
            Kullanıcı adı veya UUID bilgisi girilmelidir. Girilirse menü bu öğrencinin hesabına
            kaydedilir ve denetim izi notlara eklenir.
          </div>
        </div>
      {/if}

      {#if submitError}
        <div class="status-card--notice status-card--kesinti u-mb-md" role="alert">
          <span class="status-card__notice-icon">{@html icon('warning', 20)}</span>
          <span class="status-card__notice-text">{submitError}</span>
        </div>
      {/if}

      {#if hasImageFile}
        <div transition:slide={{ duration: getDuration(200) }}>
          <label class="form-switch-row u-mb-md">
            <input type="checkbox" class="c-input-hidden" bind:checked={photoDisclaimerAccepted} />
            <div class="c-switch">
              <div class="c-switch__handle"></div>
            </div>
            <span class="form-switch-row__text">
              Kılavuza uyup düzgün çektim, piksellerime kefilim.
            </span>
          </label>
        </div>
      {/if}

      <button
        type="submit"
        class="btn btn--primary btn--large u-w-full btn--squish"
        disabled={isSubmitting || (hasImageFile && !photoDisclaimerAccepted)}
      >
        {isSubmitting ? 'Gönderiliyor...' : 'Gönder'}
      </button>

      <div class="form-footer__links">
        <button type="button" class="text-link" onclick={() => (showEmailFallbackModal = true)}>
          Menüyü gönderemiyor musunuz?
        </button>
      </div>
    </form>
  </div>
{/if}

{#if showEmailFallbackModal}
  <Modal options={{ title: 'E-posta ile Gönder' }} onClose={() => (showEmailFallbackModal = false)}>
    {#snippet children()}
      <div class="u-text-sm u-color-muted">
        <p class="u-mb-sm">
          Eğer formu kullanamıyorsanız menüyü doğrudan e-posta adresimize iletebilirsiniz.
        </p>
        <p>
          Göndereceğiniz menüler manuel olarak incelenecektir. Lütfen menü dosyasını e-postaya
          eklemeyi unutmayın.
        </p>
      </div>
    {/snippet}

    {#snippet footer()}
      {@const subject = encodeURIComponent(`[Menü] ${selectedCity || 'Belirtilmemiş'}`)}
      {@const body = encodeURIComponent(
        `Merhaba,\n\nMenü dosyası ektedir.\n\nŞehir: ${selectedCity || ''}\n${user?.username ? `Kullanıcı Adı: ${user.username}` : ''}\n\nVarsa eklemek istediğiniz notlar...`
      )}
      <button
        type="button"
        class="btn btn--secondary"
        onclick={() => (showEmailFallbackModal = false)}>Vazgeç</button
      >
      <a class="btn btn--primary" href="mailto:menugonder@kepce.org?subject={subject}&body={body}">
        E-posta Gönder
      </a>
    {/snippet}
  </Modal>
{/if}
