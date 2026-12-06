export const year = (text) => /(?<myYear>\d{4})-(?<=-)/.exec(text).groups.myYear;
export const object = { myYear: 1, renamed: 2 };
export const escaped = (text) => /(?<myCapture>.)(?<\u{6f}ther>.)/.exec(text).groups.myCapture;
export const escapedObject = { myCapture: 1, other: 2 };
export const prefix = (text) => text.match(new RegExp("(?<myPrefix>.+)-")).groups.myPrefix;
export const prefixObject = { myPrefix: 1 };
