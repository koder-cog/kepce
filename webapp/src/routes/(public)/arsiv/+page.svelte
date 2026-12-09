<script>
  import '@/styles/pages/_archive.css';
  import { api } from '$lib/api/index.js';
  import { getCurrentCity, getCitiesData } from '$lib/stores/city.svelte.js';
  import { getMonthName } from '$lib/utils/date.js';
  import { formatFullTurkishDate } from '$lib/utils/turkish.js';
  import { normalizeItems } from '$lib/domain/menu/menu.js';
  import ArchiveRow from '$lib/components/features/menus/ArchiveRow.svelte';
  import CompactMenuCard from '$lib/components/features/menus/CompactMenuCard.svelte';
  import CitySelector from '$lib/components/features/menus/CitySelector.svelte';
  import Dropdown from '$lib/components/ui/Dropdown.svelte';
  import FilterBar from '$lib/components/ui/FilterBar.svelte';
  import QuickSearchBar from '$lib/components/ui/QuickSearchBar.svelte';
  import Loader from '$lib/components/ui/Loader.svelte';
  import EmptyState from '$lib/components/ui/EmptyState.svelte';
  import Seo from '$lib/components/ui/Seo.svelte';
  import { onMount } from 'svelte';

  let cities = $state([]);
  let selectedCity = $state(getCurrentCity());
  let selectedYear = $state('');
  let selectedMonth = $state('');
  let lastLoadedKey = $state('');
  let yearOptions = $state([]);

  let groupedMenus = $state(null);
  let mealFilter = $state('all');
  let dishQuery = $state('');
  let errorMsg = $state(null);
  let errorCode = $state(null);
  let yearsLoadToken = 0;
  let menusLoadToken = 0;
  let quickArchivePicks = $state([]);

  let isLoading = $state(false);

  const mealFilterItems = [
    { value: 'all', label: 'Tümü' },
    { value: 'breakfast', label: 'Kahvaltı' },
    { value: 'dinner', label: 'Akşam Yemeği' }
  ];

  function matchesDishQuery(menu, q) {
    if (!q) return true;
    const items = normalizeItems(menu);
    return items.some((item) => {
      if ((item.name || '').toLocaleLowerCase('tr-TR').includes(q)) return true;
      return (item.dishes || []).some((d) => (d.name || '').toLocaleLowerCase('tr-TR').includes(q));
    });
  }

  let filteredDayEntries = $derived.by(() => {
    if (!groupedMenus) return [];
    const q = dishQuery.toLocaleLowerCase('tr-TR').trim();
    return Object.entries(groupedMenus)
      .sort()
      .map(([date, dayMenus]) => {
        const filtered = dayMenus.filter((m) => {
          const mealOk = mealFilter === 'all' || m.meal_type === mealFilter;
          return mealOk && matchesDishQuery(m, q);
        });
        return [date, filtered];
      })
      .filter(([, dayMenus]) => dayMenus.length > 0);
  });

  let selectedCityName = $derived(
    cities.find((c) => c.slug === selectedCity)?.name || selectedCity
  );

  let isSearchValid = $derived(!!(selectedCity && selectedYear && selectedMonth));
  let currentKey = $derived(`${selectedCity}-${selectedYear}-${selectedMonth}`);
  let isButtonRefresh = $derived(isSearchValid && currentKey === lastLoadedKey);

  onMount(async () => {
    try {
      cities = await getCitiesData();
    } catch (err) {
      console.error('Failed to fetch cities:', err);
    }

    try {
      const highlights = await api.getArchiveHighlights(4);
      if (Array.isArray(highlights)) {
        quickArchivePicks = highlights.map((h) => ({
          city: h.city_slug,
          cityName: h.city_name,
          year: String(h.year),
          month: String(h.month),
          monthName: `${getMonthName(h.month)} ${h.year}`
        }));
      }
    } catch (err) {
      console.error('Failed to fetch archive highlights:', err);
    }
  });

  $effect(() => {
    if (selectedCity) {
      const token = ++yearsLoadToken;
      api
        .getArchiveYears(selectedCity)
        .then((years) => {
          if (token !== yearsLoadToken) return;
          yearOptions = years.map((y) => ({
            value: String(y),
            label: String(y)
          }));
          // If selectedYear is not in yearOptions, clear it
          if (selectedYear && !yearOptions.some((opt) => opt.value === selectedYear)) {
            selectedYear = '';
            selectedMonth = '';
          }
        })
        .catch((err) => {
          if (token !== yearsLoadToken) return;
          console.error('Failed to load archive years:', err);
          yearOptions = [];
        });
    } else {
      yearOptions = [];
    }
  });

  // ── Sonsuz spinner koruması ────────────────────────────────
  // Önceki kodda `finally { if (token === currentLoadToken) isLoading = false }`
  // kullanılıyordu. Eğer bir istek hiç çözülmezse (örn. kullanıcı aynı tuşa iki kez
  // basıp, eski istek takılırsa) veya bir başka istek token'ı geçersiz kılarsa,
  // `isLoading` sonsuza kadar `true` kalıyordu. Şimdi:
  //  - Spinner'ı GÖSTERMEK yalnızca en güncel istek için gecikmeli olarak tetiklenir
  //    (eski istekler ekrana geç ulaşırsa spinner patlamaz).
  //  - Spinner'ı GİZLEMEK her zaman tetiklenir; eğer arada yeni istek başladıysa
  //    onun setTimeout'ı tekrar `true` yapar, böylece spinner takılı kalmaz.
  //  - İstek çözülür çözülmez `AbortController` ile yenisi başladığında eski istek
  //    iptal edilir; cevap gelirse göz ardı edilir (yarış durumu önlenir).
  let abortController = null;

  async function handleLoad() {
    if (!isSearchValid) return;

    // Önceki isteği iptal et (yarış koşulu)
    if (abortController) abortController.abort();
    abortController = new AbortController();

    errorMsg = null;
    errorCode = null;
    groupedMenus = null;

    const token = ++menusLoadToken;
    const showLoadingTimeout = setTimeout(() => {
      if (menusLoadToken === token && !abortController.signal.aborted) {
        isLoading = true;
      }
    }, 150);

    try {
      const menus = await api.getMonthlyMenus(selectedCity, selectedYear, selectedMonth);
      // Bu noktada ya abort edilmiş olabilir ya da daha yeni bir istek başlamış olabilir;
      // her iki durumda da state'i bozmadan erken çık.
      if (abortController.signal.aborted || menusLoadToken !== token) {
        return;
      }
      lastLoadedKey = currentKey;

      if (menus.length === 0) {
        groupedMenus = {};
      } else {
        const byDate = {};
        menus.forEach((m) => {
          if (!byDate[m.serve_date]) byDate[m.serve_date] = [];
          byDate[m.serve_date].push(m);
        });
        groupedMenus = byDate;
      }
    } catch (err) {
      if (abortController.signal.aborted || err?.name === 'AbortError') return;
      errorMsg = err.message || 'Bilinmeyen hata';
      errorCode = parseInt(err.message.match(/\d{3}/)?.[0]) || 500;
    } finally {
      clearTimeout(showLoadingTimeout);
      // Spinner gizlemeyi her zaman çalıştır; eğer arada yeni istek başladıysa
      // onun `setTimeout`'ı tekrar `true` yapar - UI tutarlı kalır.
      if (menusLoadToken === token) {
        isLoading = false;
      }
    }
  }

  let monthOptions = $derived.by(() => {
    if (!selectedYear) return [];

    const now = new Date();
    const isCurrentYear = parseInt(selectedYear) === now.getFullYear();
    const currentM = now.getMonth() + 1;
    const maxMonth = isCurrentYear ? currentM : 12;

    const opts = [];
    for (let m = 1; m <= maxMonth; m++) {
      opts.push({ value: String(m), label: getMonthName(m) });
    }
    return opts;
  });

  $effect(() => {
    if (selectedYear && selectedMonth) {
      const now = new Date();
      const isCurrentYear = parseInt(selectedYear) === now.getFullYear();
      const maxMonth = isCurrentYear ? now.getMonth() + 1 : 12;
      if (parseInt(selectedMonth) > maxMonth) {
        selectedMonth = '';
      }
    }
  });

  function handleQuickSelect(pick) {
    selectedCity = pick.city;
    selectedYear = pick.year;
    selectedMonth = pick.month;
    handleLoad();
  }
</script>

<div class="archive-header">
  <h1 class="archive-title">Arşiv</h1>
</div>

<div class="archive-controls" id="archive-controls">
  <!--
    Arşiv sayfası için şehir seçimi KASITLI olarak global currentCity'den
    bağımsızdır (localOnly) ve özel "Şehrinizi göremiyor musunuz?" CTA'sını
    göstermez (showSpecial=false). Diğer sayfalardaki dropdown davranışını
    etkilemez; her iki dropdown da kendi `bind:value` state'ine yazıp bağımsız
    yaşar.
  -->
  <CitySelector
    bind:value={selectedCity}
    {cities}
    variant="primary"
    showSpecial={false}
    localOnly={true}
  />

  <Dropdown options={yearOptions} bind:value={selectedYear} placeholder="Yıl" />

  <Dropdown
    options={monthOptions}
    bind:value={selectedMonth}
    placeholder="Ay"
    disabled={!selectedYear}
  />
  <button class="archive-controls__btn" disabled={!isSearchValid} onclick={handleLoad}>
    {isButtonRefresh ? 'Yenile' : 'Göster'}
  </button>
</div>

<div id="archive-results" class:u-opacity-dim={isLoading}>
  {#if isLoading}
    <div class="empty-state-container u-fade-in">
      <Loader size="m3-loader--md" />
    </div>
  {:else if errorMsg}
    <div class="empty-state-container u-fade-in">
      <EmptyState statusCode={errorCode} desc={errorMsg} />
    </div>
  {:else if groupedMenus}
    {#if Object.keys(groupedMenus).length === 0}
      <div class="empty-state-container u-fade-in">
        <EmptyState
          statusCode={404}
          title={'Yok böyle bişii.'}
          desc={'Seçtiğiniz tarih aralığı için arşivde herhangi bir menü kaydı bulunamadı.'}
        />
      </div>
    {:else}
      <div class="u-mb-lg">
        <FilterBar
          items={mealFilterItems}
          activeValue={mealFilter}
          onSelect={(val) => (mealFilter = val)}
          hasActiveFilters={mealFilter !== 'all' || dishQuery.trim() !== ''}
          onClearAll={() => {
            mealFilter = 'all';
            dishQuery = '';
          }}
        >
          <QuickSearchBar
            bind:value={dishQuery}
            placeholder="Bu ayki yemeklerde ara (ör. mantı, mercimek)..."
            ariaLabel="Arşiv menülerinde yemek ara"
          />
        </FilterBar>
      </div>

      {#if filteredDayEntries.length === 0}
        <div class="empty-state-container u-fade-in">
          <EmptyState
            statusCode={404}
            title="Eşleşen yemek bulunamadı."
            desc="Filtreleri değiştirip tekrar deneyebilirsiniz."
          />
        </div>
      {:else if dishQuery.trim()}
        <div class="u-fade-in">
          {#each filteredDayEntries as [date, dayMenus] (date)}
            <CompactMenuCard
              card={{
                title: `${selectedCityName} - ${formatFullTurkishDate(date)}`,
                date,
                href: `/${selectedCity}?gun=${date}`,
                menus: dayMenus,
                cta: 'Günün menüsünü aç'
              }}
            />
          {/each}
        </div>
      {:else}
        <div class="u-fade-in">
          {#each filteredDayEntries as [date, dayMenus] (date)}
            <h3 class="archive-date-title">{formatFullTurkishDate(date, true)}</h3>
            <div class="meal-cards--list">
              {#each dayMenus as m (m.id)}
                <ArchiveRow menu={m} />
              {/each}
            </div>
          {/each}
        </div>
      {/if}
    {/if}
  {:else}
    <section class="archive-discovery u-fade-in">
      <div class="archive-discovery__header">
        <h2 class="archive-discovery__title">Rastgele seçenekler</h2>
      </div>

      {#if quickArchivePicks.length > 0}
        <div class="archive-quick-grid">
          {#each quickArchivePicks as pick (pick.city + '-' + pick.year + '-' + pick.month)}
            <button
              type="button"
              class="archive-quick-card btn--squish"
              onclick={() => handleQuickSelect(pick)}
            >
              <span class="archive-quick-card__city">{pick.cityName}</span>
              <span class="archive-quick-card__date">{pick.monthName}</span>
            </button>
          {/each}
        </div>
      {/if}

      <div class="archive-contrib-card">
        <p class="archive-contrib-card__text">
          Eski aylardan elinizde kalan yemek listesi varsa sisteme ekleyebiliriz.
        </p>
        <a href="/menu-gonder" class="archive-contrib-card__link">Menü gönder &rarr;</a>
      </div>
    </section>
  {/if}
</div>

<Seo
  title="Arşiv | Kepçe"
  description="Geçmiş aylarda KYK yurtlarında çıkan yemek menüleri."
  image="https://kepce.org/api/v1/public/og/page/arsiv"
/>
