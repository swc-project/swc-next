for (let i = 0; i < 2; i++) {
    class C {
        #x = i;
        static #s = i;
        get() {
            return this.#x + C.#s;
        }
    }
}
