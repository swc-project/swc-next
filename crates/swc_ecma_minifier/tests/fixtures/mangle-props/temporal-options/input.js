export const days = (duration, date) => duration.total({ unit: "days", relativeTo: date });
export const round = (duration, date) => duration.round({ largestUnit: "months", smallestUnit: "days", relativeTo: date });
export const local = { userKey: 1 };
