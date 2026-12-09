<script>
  import { api } from '#lib/api/index.js';
  import Loader from '#lib/components/ui/Loader.svelte';
  import { icon } from '#lib/components/ui/icons.js';

  let sqlQuery = $state('SELECT * FROM menus ORDER BY id DESC LIMIT 15;');
  let writeMode = $state(false);
  let isExecuting = $state(false);
  let queryResult = $state(null);
  let queryError = $state(null);

  const QUICK_QUERIES = [
    {
      label: 'Son Menüler',
      query:
        'SELECT id, city_id, serve_date, meal_type, status, created_at FROM menus ORDER BY id DESC LIMIT 20;'
    },
    {
      label: 'Son Kullanıcılar',
      query:
        'SELECT id, nickname, role, account_status, created_at FROM users ORDER BY created_at DESC LIMIT 20;'
    },
    {
      label: 'İletişim Mesajları',
      query:
        'SELECT id, email, category, subject, source, status, created_at FROM contact_messages ORDER BY id DESC LIMIT 20;'
    },
    {
      label: 'Tablo Canlı Satırları',
      query:
        'SELECT relname AS tablo, n_live_tup AS canli_satir FROM pg_stat_user_tables ORDER BY n_live_tup DESC;'
    }
  ];

  async function runQuery() {
    if (!sqlQuery.trim()) return;
    isExecuting = true;
    queryError = null;
    queryResult = null;

    try {
      queryResult = await api.executeDatabaseQuery(sqlQuery, writeMode);
    } catch (err) {
      queryError = err.message || 'Sorgu yürütülemedi.';
    } finally {
      isExecuting = false;
    }
  }

  function handleKeydown(e) {
    if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') {
      e.preventDefault();
      runQuery();
    }
  }
</script>

<div class="db-sql-section">
  <div class="u-mb-sm u-flex u-flex-justify-between u-flex-align-center u-flex-wrap u-gap-sm">
    <label for="db-sql-input" class="label u-text-xs u-color-muted">
      SQL Sorgusu (Çalıştırmak için <code>Ctrl+Enter</code>)
    </label>

    <div class="coverage-filters">
      {#each QUICK_QUERIES as q}
        <button
          type="button"
          class="btn btn--secondary btn--sm btn--squish"
          onclick={() => (sqlQuery = q.query)}
        >
          {q.label}
        </button>
      {/each}
    </div>
  </div>

  <textarea
    id="db-sql-input"
    class="db-sql-editor"
    bind:value={sqlQuery}
    onkeydown={handleKeydown}
    spellcheck="false"></textarea>

  <div class="db-sql-toolbar">
    <div class="u-flex u-flex-align-center u-gap-md u-flex-wrap">
      <label class="form-switch-row u-text-sm u-color-text">
        <input type="checkbox" class="c-input-hidden" bind:checked={writeMode} />
        <span class="c-switch"><span class="c-switch__handle"></span></span>
        <strong>Yazma İzni (Write Mode)</strong>
      </label>
      <span class="u-text-xs u-color-muted">
        {writeMode
          ? 'Veri değiştiren sorgular çalıştırılabilir.'
          : 'Salt okunur mod devrede (SELECT)'}
      </span>
    </div>

    <div class="u-flex u-flex-align-center u-gap-sm">
      <button
        type="button"
        class="btn btn--secondary btn--squish"
        onclick={() => {
          sqlQuery = '';
          queryResult = null;
          queryError = null;
        }}
      >
        Temizle
      </button>
      <button
        type="button"
        class="btn btn--primary btn--squish"
        disabled={isExecuting}
        onclick={runQuery}
      >
        {#if isExecuting}
          <Loader size={16} />
          Çalıştırılıyor...
        {:else}
          {@html icon('chevronRight', 16)}
          Çalıştır
        {/if}
      </button>
    </div>
  </div>

  {#if queryError}
    <div class="u-mt-lg alert alert--danger">
      <strong>Sorgu Başarısız:</strong>
      <p class="u-mt-xs u-font-mono u-text-xs">{queryError}</p>
    </div>
  {/if}

  {#if queryResult}
    <div class="u-mt-lg">
      <div class="u-flex u-flex-justify-between u-flex-align-center u-mb-sm">
        <span class="badge badge--neutral">
          Süre: {queryResult.duration_ms} ms · Etkilenen / Dönen: {queryResult.affected_rows} satır
        </span>
      </div>

      <div class="admin-table-wrapper" role="region" aria-label="Sorgu Sonuçları">
        <table class="admin-table">
          <thead>
            <tr>
              {#each queryResult.columns as col}
                <th class="u-font-mono">{col}</th>
              {/each}
            </tr>
          </thead>
          <tbody>
            {#if queryResult.rows.length === 0}
              <tr>
                <td
                  colspan={queryResult.columns.length || 1}
                  class="u-text-center u-p-lg u-color-muted"
                >
                  Sorgu başarıyla çalıştı, döndürülen satır yok.
                </td>
              </tr>
            {:else}
              {#each queryResult.rows as row, idx (idx)}
                <tr>
                  {#each queryResult.columns as col}
                    {@const val = row[col]}
                    <td class="db-cell-mono">
                      {#if val === null || val === undefined}
                        <span class="u-color-muted">NULL</span>
                      {:else if typeof val === 'boolean'}
                        <span class:u-color-primary={val}>{val ? 'true' : 'false'}</span>
                      {:else if typeof val === 'object'}
                        <span>{JSON.stringify(val)}</span>
                      {:else}
                        <span>{String(val)}</span>
                      {/if}
                    </td>
                  {/each}
                </tr>
              {/each}
            {/if}
          </tbody>
        </table>
      </div>
    </div>
  {/if}
</div>
