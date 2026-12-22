let t={a:1,b:2,c(){return this.a}};t.a=t.b+t.c();const{a:e,b:alias}=t;class Widget{d=1;get e(){return this.d}}const s="a"in t;export{e as firstItem,alias,Widget,s as hasFirst};
