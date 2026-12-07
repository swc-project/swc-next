function handler(){}function run(n){var r=n();return[handler,r]}function local(n){function r(){}return[r,n()]}function withCallee(scope){with(scope){let n=handler;return n()}}
