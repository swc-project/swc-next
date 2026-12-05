export const year = (text) => /(?<myYear>\d{4})-(?<=-)/.exec(text).groups.myYear;
export const object = { myYear: 1, renamed: 2 };
