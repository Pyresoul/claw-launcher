<script lang="ts">
  import { onMount } from "svelte";
  import { imageUrl, statistics, type Art, type Game, type PadEvent, type Statistics } from "./api";
  import { formatPlaytime } from "./format";
  import { errText, locale, tr } from "./i18n.svelte";
  import { lastWeek, thisYear } from "./stats";

  let { games, art, onclose }: { games: Game[]; art: Record<string, Art>; onclose: () => void } = $props();

  let s = $state<Statistics | null>(null);
  let error = $state("");
  const now = Date.now();
  const title = (id: string) => games.find((g) => g.id === id)?.title ?? id;
  const week = $derived(lastWeek(s?.sessions ?? [], now));
  const weekMinutes = $derived(week.reduce((a, d) => a + d.minutes, 0));
  const peak = $derived(Math.max(60, ...week.map((d) => d.minutes)));
  const top = $derived(Object.entries(s?.minutes ?? {}).sort((a, b) => b[1] - a[1]).slice(0, 5));
  const since = (t: number) => (s?.unlocks ?? []).filter((u) => u.time * 1000 >= t).length;
  const yearStart = new Date(new Date(now).getFullYear(), 0, 1).getTime();
  const hm = (m: number) => (m === 0 ? "" : m < 60 ? `${m} min` : `${Math.floor(m / 60)}:${String(m % 60).padStart(2, "0")} h`);
  const first = $derived(s?.sessions[0]?.end);

  /** Pad input while the page is open. */
  export function handle(e: PadEvent) {
    if (e === "back") onclose();
  }

  onMount(() => {
    statistics().then((v) => (s = v)).catch((err) => (error = errText(err)));
  });
</script>

<div class="sheet" role="dialog" aria-label={tr("Statistik", "Statistics")}>
  <h1>{tr("Statistik", "Statistics")}</h1>
  {#if !s}
    <p class="page-empty">{error || tr("Wird ausgewertet …", "Evaluating …")}</p>
  {:else}
    <div class="cols">
      <section>
        <h2>{tr("Letzte 7 Tage", "Last 7 days")}<span>{hm(weekMinutes) || "0 h"}</span></h2>
        <div class="bars">
          {#each week as d}
            <div><em>{hm(d.minutes)}</em><i style:height="{(d.minutes / peak) * 100}%"></i><small>{new Date(d.day).toLocaleDateString(locale(), { weekday: "short" })}</small></div>
          {/each}
        </div>
        <dl>
          <div><dt>{tr("Dieses Jahr gespielt", "Played this year")}</dt><dd>{hm(thisYear(s.sessions, now)) || "0 h"}</dd></div>
          <div><dt>{tr("Neue Erfolge in 7 Tagen", "New achievements in 7 days")}</dt><dd>{since(week[0].day)}</dd></div>
          <div><dt>{tr("Neue Erfolge dieses Jahr", "New achievements this year")}</dt><dd>{since(yearStart)}</dd></div>
        </dl>
        <p class="note">{first ? tr(`Spielzeiten erfasst seit ${new Date(first * 1000).toLocaleDateString(locale())}`, `Play time recorded since ${new Date(first * 1000).toLocaleDateString(locale())}`) : tr("Spielzeiten werden ab jetzt erfasst", "Play time is recorded from now on")}</p>
      </section>
      <section>
        <h2>{tr("Meistgespielt insgesamt", "Most played overall")}</h2>
        <ol>
          {#each top as [id, minutes]}
            <li>
              <span class="cover" style:background-image={art[id]?.cover ? `url("${imageUrl(art[id].cover)}")` : "none"}></span>
              <span class="what"><b>{title(id)}</b><span class="track"><span style:width="{(minutes / top[0][1]) * 100}%"></span></span></span>
              <span class="num">{formatPlaytime(minutes)}</span>
            </li>
          {/each}
        </ol>
      </section>
      <section>
        <h2>{tr("Letzte Erfolge", "Latest achievements")}</h2>
        <ol>
          {#each s.unlocks.slice(0, 7) as u}
            <li>{#if u.icon}<img src={u.icon} alt="" />{/if}<span class="what"><b>{u.name}</b><small>{title(u.id)}</small></span></li>
          {/each}
        </ol>
      </section>
    </div>
  {/if}
  <div class="keys-hint hint"><span><b>B</b>{tr("Zurück", "Back")}</span></div>
</div>

<style>
  h1 { margin: 0; font-size: 2.75rem; font-weight: 600; line-height: 1.15; letter-spacing: -0.02em; }
  .cols { flex: 1; min-height: 0; display: grid; grid-template-columns: 1.2fr 1fr 1fr; gap: 3.5rem; padding-top: 2rem; }
  section { min-width: 0; }
  h2 { margin: 0 0 1.25rem; display: flex; justify-content: space-between; font-size: 1.1875rem; font-weight: 600; }
  .bars { display: grid; grid-template-columns: repeat(7, 1fr); gap: 0.5rem; height: 14rem; }
  .bars div { display: flex; flex-direction: column; justify-content: flex-end; align-items: center; gap: 0.375rem; min-height: 0; }
  .bars i { width: 100%; min-height: 0.1875rem; flex-shrink: 1; border-radius: 0.25rem 0.25rem 0 0; background: var(--focus); transform-origin: bottom; animation: grow 600ms var(--ease); }
  @keyframes grow { from { transform: scaleY(0); } }
  .bars em { font-style: normal; font-size: 0.8125rem; white-space: nowrap; color: var(--ink-2); font-variant-numeric: tabular-nums; }
  .bars small { font-size: 0.9375rem; color: var(--ink-2); }
  dl { margin: 2rem 0 0; }
  dl div { display: flex; justify-content: space-between; padding: 0.625rem 0; border-top: 1px solid var(--line); font-size: 1.0625rem; }
  dt { color: var(--ink-2); }
  dd { margin: 0; font-weight: 600; font-variant-numeric: tabular-nums; }
  .note { margin: 0.75rem 0 0; font-size: 0.9375rem; color: var(--ink-3); }
  ol { list-style: none; margin: 0; padding: 0; display: grid; gap: 1rem; }
  li { display: flex; align-items: center; gap: 1rem; min-width: 0; }
  .cover { width: 3rem; aspect-ratio: 2 / 3; border-radius: 0.375rem; background: var(--panel) center / cover; flex-shrink: 0; }
  img { width: 3rem; height: 3rem; border-radius: 0.375rem; flex-shrink: 0; }
  .what { flex: 1; min-width: 0; display: grid; gap: 0.375rem; }
  .what b { font-size: 1.0625rem; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .what small { font-size: 0.9375rem; color: var(--ink-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .track { height: 0.25rem; border-radius: 999px; background: var(--fill-2); overflow: hidden; }
  .track span { display: block; height: 100%; border-radius: inherit; background: var(--focus); }
  .num { font-size: 1rem; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .hint { height: 4rem; flex-shrink: 0; justify-content: flex-end; font-size: 1.0625rem; }
</style>
