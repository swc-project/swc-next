// @ts-expect-error
(missingSource as Service).select({ first: firstValue, second: secondValue }).finish();
