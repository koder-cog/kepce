<script>
  import { icon } from '#lib/components/ui/icons.js';
  import { formatFullTurkishDate } from '#lib/utils/turkish.js';
  import { normalizeItems, groupItems } from '#lib/domain/menu/menu.js';

  let { card = null } = $props();

  let formattedDate = $derived(card?.date ? formatFullTurkishDate(card.date, true) : null);
</script>

{#if card}
  <aside class="c-compact-card" aria-label="Menü Özeti">
    <div class="c-compact-card__top">
      <h2 class="c-compact-card__title">
        <a href={card.href}>{card.title}</a>
      </h2>
      {#if formattedDate}
        <time class="c-compact-card__date">{formattedDate}</time>
      {/if}
    </div>

    {#if card.menus && card.menus.length > 0}
      <div class="c-compact-card__meals">
        {#each card.menus as meal}
          {@const items = groupItems(normalizeItems(meal))}
          <div class="c-compact-card__meal-box">
            <div class="c-compact-card__meal-header">
              <span class="c-compact-card__meal-type">
                {meal.meal_type === 'breakfast' ? 'Kahvaltı' : 'Akşam Yemeği'}
              </span>
              {#if meal.calorie_range_min && meal.calorie_range_max}
                <span class="c-compact-card__meal-cal">
                  {meal.calorie_range_min === meal.calorie_range_max
                    ? `~${meal.calorie_range_min} kcal`
                    : `${meal.calorie_range_min} - ${meal.calorie_range_max} kcal`}
                </span>
              {:else if meal.total_calories || meal.calculated_calories}
                <span class="c-compact-card__meal-cal">
                  ~{meal.total_calories || meal.calculated_calories} kcal
                </span>
              {/if}
            </div>

            {#if items.length > 0}
              <ul class="c-compact-card__dishes">
                {#each items as item}
                  {@const dishes =
                    item.dishes && item.dishes.length > 0 ? item.dishes : [{ name: item.name }]}
                  {#each dishes as dish, idx}
                    {#if idx > 0}
                      <li class="c-compact-card__dish-separator">
                        <span class="c-compact-card__dish-separator-text">- ya da -</span>
                      </li>
                    {/if}
                    <li class="c-compact-card__dish-item">
                      <span class="c-compact-card__dish-bullet">•</span>
                      <span class="c-compact-card__dish-name">{dish.name}</span>
                      {#if dish.weight}
                        <span class="c-compact-card__dish-portion">({dish.weight})</span>
                      {/if}
                    </li>
                  {/each}
                {/each}
              </ul>
            {:else}
              <p class="c-compact-card__dish-empty">Menü detayı bulunmuyor</p>
            {/if}
          </div>
        {/each}
      </div>
    {:else if card.description}
      <p class="c-compact-card__desc">{card.description}</p>
    {/if}

    {#if card.href}
      <div class="c-compact-card__footer">
        <a href={card.href} class="c-compact-card__more-link">
          <span>{card.cta || 'Detayları incele'}</span>
          {@html icon('arrowRight', 14)}
        </a>
      </div>
    {/if}
  </aside>
{/if}
