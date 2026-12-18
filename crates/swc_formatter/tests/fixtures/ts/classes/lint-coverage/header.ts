// @ts-expect-error
class Baz2 extends Missing { // eslint-disable-line no-undef
    method() {   return 1 }
}
