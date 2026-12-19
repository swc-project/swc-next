const guide = [
  {
    "text": "Introduction",
    "items": [
      {
        "text": "Overview",
        "link": "/"
      },
      {
        "text": "Compatibility",
        "link": "/guide/compatibility"
      }
    ]
  },
  {
    "text": "Getting started",
    "items": [
      {
        "text": "Install",
        "link": "/guide/install"
      },
      {
        "text": "Parser",
        "link": "/guide/parser"
      },
      {
        "text": "Walk",
        "link": "/guide/walk"
      },
      {
        "text": "Generator",
        "link": "/guide/generator"
      },
      {
        "text": "Transformer",
        "link": "/guide/transformer"
      }
    ]
  },
  {
    "text": "Plugins",
    "items": [
      {
        "text": "Using plugins",
        "link": "/guide/plugins/using-plugins"
      },
      {
        "text": "JavaScript plugins",
        "link": "/guide/plugins/javascript"
      }
    ]
  }
];

export const sidebar = {
  "/": guide,
  "/guide/": guide,
  "/api/": [
    {
      "text": "API reference",
      "items": [
        {
          "text": "Overview",
          "link": "/api/"
        }
      ]
    },
    {
      "text": "JavaScript",
      "items": [
        {
          "text": "Core",
          "link": "/api/javascript/core"
        },
        {
          "text": "Parser",
          "link": "/api/javascript/parser"
        },
        {
          "text": "Walk",
          "link": "/api/javascript/walk"
        },
        {
          "text": "Generator",
          "link": "/api/javascript/generator"
        },
        {
          "text": "Transformer",
          "link": "/api/javascript/transformer"
        },
        {
          "text": "Minifier",
          "link": "/api/javascript/minifier"
        },
        {
          "text": "AST types",
          "link": "/api/javascript/types"
        },
        {
          "text": "Semantic",
          "link": "/api/javascript/semantic"
        }
      ]
    },
    {
      "text": "Compiler components",
      "items": [
        {
          "text": "Overview",
          "link": "/api/components/"
        },
        {
          "text": "Semantic analysis",
          "link": "/api/components/semantic"
        },
        {
          "text": "Minifier",
          "link": "/api/components/minifier"
        },
        {
          "text": "Type strip",
          "link": "/api/components/type-strip"
        },
        {
          "text": "Isolated declarations",
          "link": "/api/components/isolated-declarations"
        }
      ]
    }
  ],
  "/architecture/": [
    {
      "text": "Architecture",
      "items": [
        {
          "text": "Flat AST",
          "link": "/architecture/flat-ast"
        },
        {
          "text": "FFI",
          "link": "/architecture/ffi"
        },
        {
          "text": "Wasm Plugin",
          "link": "/architecture/wasm-plugin"
        }
      ]
    }
  ],
  "/resources/": [
    {
      "text": "Team",
      "link": "/resources/team"
    },
    {
      "text": "Sponsors",
      "link": "/resources/sponsors"
    },
    {
      "text": "Customers",
      "link": "/resources/customers"
    },
    {
      "text": "Roadmap",
      "link": "https://github.com/swc-project/swc-next/issues/181"
    },
    {
      "text": "Releases",
      "link": "https://github.com/swc-project/swc-next/releases"
    }
  ]
};
