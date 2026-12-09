function coalesce(x){return x!=null?x:fallback()}function access(x){if(x!=null)return x.value}function assign(x){return x||(x=init())}function caught(){try{run()}catch(e){recover()}}
