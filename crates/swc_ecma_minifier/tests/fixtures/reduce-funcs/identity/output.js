function named(n){var u=function u(){n.push(u)};[0,1].map(()=>u())}function callee(n){var u=function(){n.push(arguments.callee)};[0,1].map(()=>u())}function same(n){return function u(){n.push(u)}()}
