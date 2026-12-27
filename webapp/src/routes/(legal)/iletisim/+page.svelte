<script>
  import '#styles/pages/_content.css';
  import { api } from '#lib/api/index.js';
  import { icon } from '#lib/components/ui/icons.js';
  import { showToast } from '#lib/components/ui/toast.js';
  import Dropdown from '#lib/components/ui/Dropdown.svelte';
  import Seo from '#lib/components/ui/Seo.svelte';

  const MAX_DESC = 2000;
  const MAX_SUBJ = 150;

  let email = $state('');
  let category = $state('error');
  let subject = $state('');
  let description = $state('');

  let isLoading = $state(false);
  let errorMsg = $state('');
  let errors = $state({});

  let descLength = $derived(description.length);
  let subjLength = $derived(subject.length);

  async function handleSubmit(e) {
    e.preventDefault();
    errors = {};
    errorMsg = '';

    if (!email.includes('@')) {
      errors.email = 'Geçerli bir e-posta giriniz.';
      return;
    }
    if (!subject.trim()) {
      errors.subject = 'Konu alanı zorunludur.';
      return;
    }
    if (subject.length > MAX_SUBJ) {
      errors.subject = `Konu en fazla ${MAX_SUBJ} karakter olabilir.`;
      return;
    }
    if (category === 'other' && !description.trim()) {
      errors.description = 'Lütfen diğer kategorisi için bir açıklama giriniz.';
      return;
    }
    if (description.length > MAX_DESC) {
      errors.description = `Açıklama çok uzun (maks. ${MAX_DESC} karakter).`;
      return;
    }

    isLoading = true;

    try {
      await api.submitContactForm({
        email,
        report_type: category,
        subject: subject.trim(),
        description: description.trim(),
        source: 'kepce',
        page_url: typeof window !== 'undefined' ? window.location.href : null
      });
      showToast('Teşekkürler! Mesajınız başarıyla iletildi.');

      // Reset form
      subject = '';
      description = '';
      category = 'error';
    } catch (err) {
      errorMsg = err.message || 'Bir hata oluştu.';
      showToast(errorMsg, { type: 'error' });
    } finally {
      isLoading = false;
    }
  }
</script>

<Seo
  title="İletişim | Kepçe"
  description="Kepçe geliştiricisi ile iletişime geçin. Hata bildirimleri, menü katkıları, öneriler ve sorularınız için iletişim formu."
  image="https://kepce.org/api/v1/public/og/page/iletisim"
/>

<div class="content-page">
  <div class="content-page__header">
    <h1 class="content-page__title">İletişim</h1>
  </div>
  <div class="content-page__body">
    <section>
      <h2>Dikkat edilecek hususlar</h2>
      <ol>
        <li>
          İletişime geçmeden önce sorunuzun <strong
            ><a href="/sss" data-link>Sıkça Sorulabilecek Sorular</a></strong
          > sayfasında cevaplanıp cevaplanmadığını kontrol edin.
        </li>
        <li>
          Sistemle ilgili teknik hataları "Hata Bildir" kategorisini seçerek detaylıca
          iletebilirsiniz.
        </li>
        <li>
          Yasadışı veya hak ihlali içeren içerikler için "Uyar-Kaldır" bildirimlerinizi bu form
          üzerinden veya doğrudan e-posta ile yapabilirsiniz.
        </li>
      </ol>
    </section>

    <section class="contact-form-section">
      <div class="contact-form-card">
        {#if errorMsg}
          <div
            id="contact-error-container"
            class="status-card--notice status-card--kesinti u-mb-md"
            role="alert"
          >
            <span class="status-card__notice-icon">{@html icon('warning', 20)}</span>
            <span class="status-card__notice-text">{errorMsg}</span>
          </div>
        {/if}

        <form id="contact-form" onsubmit={handleSubmit}>
          <div
            class="form-group form-group--floating"
            class:form-group--error={errors.email}
            data-error={errors.email}
          >
            <input type="email" id="contact-email" bind:value={email} required placeholder=" " />
            <label class="form-label" for="contact-email"
              >E-posta Adresiniz <span class="form-required-mark">*</span></label
            >
          </div>

          <div class="form-group">
            <div class="form-label">
              Kategori <span class="form-required-mark">*</span>
            </div>
            <Dropdown
              options={[
                { value: 'error', label: 'Hata Bildirimi' },
                { value: 'legal', label: 'Yasal / Uyar-Kaldır' },
                { value: 'suggest', label: 'Öneri / Geri Bildirim' },
                { value: 'other', label: 'Diğer' }
              ]}
              bind:value={category}
            />
          </div>

          <div class="u-flex u-flex-col">
            <div
              class="form-group form-group--floating"
              class:form-group--error={errors.subject}
              data-error={errors.subject}
            >
              <input
                type="text"
                id="contact-subject"
                bind:value={subject}
                required
                maxlength={MAX_SUBJ}
                placeholder=" "
              />
              <label class="form-label" for="contact-subject"
                >Konu <span class="form-required-mark">*</span></label
              >
            </div>
            <span
              class="c-char-counter"
              class:c-char-counter--over={subjLength > MAX_SUBJ}
              id="contact-subject-char-counter"
            >
              {subjLength} / {MAX_SUBJ}
            </span>
          </div>

          <div class="u-flex u-flex-col">
            <div
              class="form-group form-group--floating"
              class:form-group--error={errors.description}
              data-error={errors.description}
            >
              <textarea id="contact-description" bind:value={description} placeholder=" " rows="6"
              ></textarea>
              <label class="form-label" for="contact-description">Açıklama</label>
            </div>
            <span
              class="c-char-counter"
              class:c-char-counter--over={descLength > MAX_DESC}
              id="contact-char-counter"
            >
              {descLength} / {MAX_DESC}
            </span>
          </div>

          <button type="submit" class="btn btn--primary" id="contact-submit" disabled={isLoading}>
            {isLoading ? 'Gönderiliyor…' : 'Gönder'}
          </button>
        </form>
      </div>
    </section>

    <section class="contact-info-section">
      <h2>Proje bilgileri</h2>
      <p>
        5651 sayılı Kanun uyarınca yer sağlayıcıya ilişkin tanıtıcı bilgiler aşağıdadır:
        <br /><br />
        <strong>Yer Sağlayıcı:</strong> Kazım Geleş<br />
        <strong>E-posta:</strong>
        <a href="mailto:yasal@kepce.org">yasal@kepce.org</a><br />
        <strong>İletişim:</strong> Yukarıdaki form veya e-posta adresi üzerinden resmi başvurularınızı
        iletebilirsiniz.
      </p>
    </section>
  </div>
</div>
