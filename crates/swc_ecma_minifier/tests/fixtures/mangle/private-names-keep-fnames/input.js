export class A { #b() {} #c = 1; d() { return [this.#b.name, this.#c]; } }
