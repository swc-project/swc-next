declare const ready: boolean;
declare function run(): void;

while (ready) run();
// prettier-ignore
// @ts-expect-error
([ 1 ]).missing();
