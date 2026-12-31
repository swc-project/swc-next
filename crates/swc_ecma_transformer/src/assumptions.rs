//! Semantic trade-offs shared by the rewrites that use them.

use bitflags::bitflags;

bitflags! {
    /// [Compiler assumptions](https://babeljs.io/docs/en/assumptions) shared by all plug-ins.
    ///
    /// The default follows Babel 8 and enables only [`Self::NO_NEW_ARROWS`].
    /// Use [`Self::empty`] to clear every assumption. [`Self::all`] is a
    /// mask that includes both mutually exclusive private field strategies.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct Assumptions: u32 {
        /// Array-like values without an iterator can be read by index.
        ///
        /// [`arrayLikeIsIterable`](https://babeljs.io/docs/en/assumptions#arraylikeisiterable)
        const ARRAY_LIKE_IS_ITERABLE = 1 << 0;

        /// Re-exported bindings keep their initial values.
        ///
        /// [`constantReexports`](https://babeljs.io/docs/en/assumptions#constantreexports)
        const CONSTANT_REEXPORTS = 1 << 1;

        /// Class and object prototype chains are stable.
        ///
        /// [`constantSuper`](https://babeljs.io/docs/en/assumptions#constantsuper)
        const CONSTANT_SUPER = 1 << 2;

        /// The module marker can be enumerable.
        ///
        /// [`enumerableModuleMeta`](https://babeljs.io/docs/en/assumptions#enumerablemodulemeta)
        const ENUMERABLE_MODULE_META = 1 << 3;

        /// Callers do not observe the declared arity of functions.
        ///
        /// [`ignoreFunctionLength`](https://babeljs.io/docs/en/assumptions#ignorefunctionlength)
        const IGNORE_FUNCTION_LENGTH = 1 << 4;

        /// Primitive coercion is independent of the requested hint.
        ///
        /// [`ignoreToPrimitiveHint`](https://babeljs.io/docs/en/assumptions#ignoretoprimitivehint)
        const IGNORE_TO_PRIMITIVE_HINT = 1 << 5;

        /// Iterated values have array semantics.
        ///
        /// [`iterableIsArray`](https://babeljs.io/docs/en/assumptions#iterableisarray)
        const ITERABLE_IS_ARRAY = 1 << 6;

        /// Template objects can be passed to tags without freezing them.
        ///
        /// [`mutableTemplateObject`](https://babeljs.io/docs/en/assumptions#mutabletemplateobject)
        const MUTABLE_TEMPLATE_OBJECT = 1 << 7;

        /// Classes are only invoked with new.
        ///
        /// [`noClassCalls`](https://babeljs.io/docs/en/assumptions#noclasscalls)
        const NO_CLASS_CALLS = 1 << 8;

        /// The prototype property of a class is never reassigned.
        ///
        /// [`noClassPrototypeAssign`](https://babeljs.io/docs/en/assumptions#noclassprototypeassign)
        const NO_CLASS_PROTOTYPE_ASSIGN = 1 << 9;

        /// Derived constructors never return non-undefined primitives.
        ///
        /// [`noConstructorPrimitiveReturn`](https://babeljs.io/docs/en/assumptions#noconstructorprimitivereturn)
        const NO_CONSTRUCTOR_PRIMITIVE_RETURN = 1 << 10;

        /// Loose null comparisons identify exactly null and undefined.
        ///
        /// [`noDocumentAll`](https://babeljs.io/docs/en/assumptions#nodocumentall)
        const NO_DOCUMENT_ALL = 1 << 11;

        /// Importers never inspect a partially initialized module namespace.
        ///
        /// [`noIncompleteNsImportDetection`](https://babeljs.io/docs/en/assumptions#noincompletensimportdetection)
        const NO_INCOMPLETE_NS_IMPORT_DETECTION = 1 << 12;

        /// Arrow functions are never called as constructors.
        ///
        /// [`noNewArrows`](https://babeljs.io/docs/en/assumptions#nonewarrows)
        const NO_NEW_ARROWS = 1 << 13;

        /// Private fields are always accessed after initialization.
        ///
        /// [`noUninitializedPrivateFieldAccess`](https://babeljs.io/docs/en/assumptions#nouninitializedprivatefieldaccess)
        const NO_UNINITIALIZED_PRIVATE_FIELD_ACCESS = 1 << 14;

        /// Derived constructors only access this after calling super.
        ///
        /// [`noUninitializedThis`](https://babeljs.io/docs/en/assumptions#nouninitializedthis)
        const NO_UNINITIALIZED_THIS = 1 << 15;

        /// Object rest can omit enumerable symbol keys.
        ///
        /// [`objectRestNoSymbols`](https://babeljs.io/docs/en/assumptions#objectrestnosymbols)
        const OBJECT_REST_NO_SYMBOLS = 1 << 16;

        /// Store private fields using symbols instead of string keys.
        ///
        /// [`privateFieldsAsSymbols`](https://babeljs.io/docs/en/assumptions#privatefieldsassymbols)
        const PRIVATE_FIELDS_AS_SYMBOLS = 1 << 17;

        /// Store private fields using generated string keys.
        ///
        /// [`privateFieldsAsProperties`](https://babeljs.io/docs/en/assumptions#privatefieldsasproperties)
        const PRIVATE_FIELDS_AS_PROPERTIES = 1 << 18;

        /// Reading a property more than once has no observable side effects.
        ///
        /// [`pureGetters`](https://babeljs.io/docs/en/assumptions#puregetters)
        const PURE_GETTERS = 1 << 19;

        /// Class methods can be installed by assignment.
        ///
        /// [`setClassMethods`](https://babeljs.io/docs/en/assumptions#setclassmethods)
        const SET_CLASS_METHODS = 1 << 20;

        /// Computed object properties can be created by assignment.
        ///
        /// [`setComputedProperties`](https://babeljs.io/docs/en/assumptions#setcomputedproperties)
        const SET_COMPUTED_PROPERTIES = 1 << 21;

        /// Writing a field by assignment cannot invoke an inherited setter.
        ///
        /// [`setPublicClassFields`](https://babeljs.io/docs/en/assumptions#setpublicclassfields)
        const SET_PUBLIC_CLASS_FIELDS = 1 << 22;

        /// Object spread can use assignment to copy properties.
        ///
        /// [`setSpreadProperties`](https://babeljs.io/docs/en/assumptions#setspreadproperties)
        const SET_SPREAD_PROPERTIES = 1 << 23;

        /// Closing an unfinished iterator has no observable effect.
        ///
        /// [`skipForOfIteratorClosing`](https://babeljs.io/docs/en/assumptions#skipforofiteratorclosing)
        const SKIP_FOR_OF_ITERATOR_CLOSING = 1 << 24;

        /// Base constructors accept ordinary calls with an explicit receiver.
        ///
        /// [`superIsCallableConstructor`](https://babeljs.io/docs/en/assumptions#superiscallableconstructor)
        const SUPER_IS_CALLABLE_CONSTRUCTOR = 1 << 25;
    }
}

impl Default for Assumptions {
    fn default() -> Self {
        Self::NO_NEW_ARROWS
    }
}

impl Assumptions {
    /// Start with the [loose preset](https://babeljs.io/docs/assumptions#migrating-from-babelpreset-envs-loose-and-spec-modes).
    ///
    /// This can change observable behavior. For example, object rest omits
    /// symbol keys unless you override that flag.
    ///
    /// ```
    /// use swc_next_ecma_transformer::Assumptions;
    ///
    /// let mut assumptions = Assumptions::loose();
    /// assumptions.set(Assumptions::OBJECT_REST_NO_SYMBOLS, false);
    /// assert!(!assumptions.contains(Assumptions::OBJECT_REST_NO_SYMBOLS));
    /// ```
    pub fn loose() -> Self {
        Self::default()
            | Self::ARRAY_LIKE_IS_ITERABLE
            | Self::CONSTANT_REEXPORTS
            | Self::IGNORE_FUNCTION_LENGTH
            | Self::IGNORE_TO_PRIMITIVE_HINT
            | Self::MUTABLE_TEMPLATE_OBJECT
            | Self::NO_CLASS_CALLS
            | Self::NO_CLASS_PROTOTYPE_ASSIGN
            | Self::NO_CONSTRUCTOR_PRIMITIVE_RETURN
            | Self::NO_DOCUMENT_ALL
            | Self::OBJECT_REST_NO_SYMBOLS
            | Self::PRIVATE_FIELDS_AS_PROPERTIES
            | Self::PURE_GETTERS
            | Self::SET_CLASS_METHODS
            | Self::SET_COMPUTED_PROPERTIES
            | Self::SET_PUBLIC_CLASS_FIELDS
            | Self::SET_SPREAD_PROPERTIES
            | Self::SKIP_FOR_OF_ITERATOR_CLOSING
            | Self::SUPER_IS_CALLABLE_CONSTRUCTOR
    }
}
