import type { Session } from "./api";

const DAY = 86400_000;
const midnight = (t: number) => new Date(t).setHours(0, 0, 0, 0);

/** Minutes per day for the last 7 days, oldest first. A session counts for the day it ended. */
export function lastWeek(sessions: Session[], now: number): { day: number; minutes: number }[] {
  return Array.from({ length: 7 }, (_, i) => {
    // Noon avoids the hour that daylight saving adds or removes.
    const day = midnight(midnight(now) + DAY / 2 - (6 - i) * DAY);
    return { day, minutes: sessions.filter((s) => midnight(s.end * 1000) === day).reduce((a, s) => a + s.minutes, 0) };
  });
}

/** Minutes played in the year of `now`. */
export function thisYear(sessions: Session[], now: number): number {
  const year = new Date(now).getFullYear();
  return sessions.filter((s) => new Date(s.end * 1000).getFullYear() === year).reduce((a, s) => a + s.minutes, 0);
}
