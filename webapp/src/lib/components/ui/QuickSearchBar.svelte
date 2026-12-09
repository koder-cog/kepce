<script>
  import { icon } from '#lib/components/ui/icons.js';

  let {
    value = $bindable(''),
    placeholder = 'Ara...',
    ariaLabel = 'Hızlı arama',
    isLoading = false,
    enableSlashShortcut = true,
    onSubmit = null
  } = $props();

  let inputEl = $state(null);

  $effect(() => {
    if (!enableSlashShortcut) return;

    const handleGlobalKeydown = (e) => {
      const activeEl = document.activeElement;
      const isInputActive =
        activeEl &&
        (activeEl.tagName === 'INPUT' ||
          activeEl.tagName === 'TEXTAREA' ||
          activeEl.isContentEditable);

      if (e.key === '/' && !isInputActive) {
        e.preventDefault();
        if (inputEl) {
          inputEl.focus();
          inputEl.select();
        }
        return;
      }

      if (e.key === 'Escape' && activeEl === inputEl) {
        if (value) {
          value = '';
        } else {
          inputEl.blur();
        }
      }
    };

    window.addEventListener('keydown', handleGlobalKeydown);
    return () => window.removeEventListener('keydown', handleGlobalKeydown);
  });

  function handleFormSubmit(e) {
    e.preventDefault();
    onSubmit?.(value);
  }
</script>

<form class="c-quick-search" onsubmit={handleFormSubmit} role="search">
  <input
    type="search"
    class="c-quick-search__input"
    {placeholder}
    bind:value
    bind:this={inputEl}
    aria-label={ariaLabel}
    autocomplete="off"
  />

  {#if value}
    <button
      type="button"
      class="c-quick-search__action"
      onclick={() => {
        value = '';
        inputEl?.focus();
      }}
      aria-label="Aramayı temizle"
      title="Temizle (Esc)"
    >
      {@html icon('close', 16)}
    </button>
  {:else if enableSlashShortcut}
    <span class="c-quick-search__hint" aria-hidden="true">/</span>
  {:else}
    <span class="c-quick-search__action" aria-hidden="true">
      {@html icon('search', 18)}
    </span>
  {/if}

  {#if isLoading}
    <div class="c-quick-search__pulse" aria-hidden="true"></div>
  {/if}
</form>
