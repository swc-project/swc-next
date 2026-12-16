export const since = (a, b) => a.since(b).days + a.until(b).days;
export const fields = (a) => a.daysInMonth + ":" + a.monthCode + ":" + a.dayOfWeek;
export const instant = (a) => a.subtract({ hours: 1 }).epochMilliseconds + ":" + a.toZonedDateTimeISO("UTC").withCalendar("iso8601").calendarId;
export const now = (now) => now.plainDateISO("UTC").calendarId;
export const local = { userKey: 1 };
