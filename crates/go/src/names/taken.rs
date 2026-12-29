//! Names that are taken.

/// Words of the language, and names that it has without importing anything.
pub const LANGUAGE: &str = "break case chan const continue default defer else fallthrough for func \
    go goto if import interface map package range return select struct switch type var \
    any append bool byte cap clear close comparable complex complex64 complex128 copy delete error \
    false float32 float64 imag int int8 int16 int32 int64 iota len make max min new nil panic print \
    println real recover rune string true uint uint8 uint16 uint32 uint64 uintptr init main";

/// Packages at the top of the standard library, and words that the tools keep.
pub const STANDARD: &str = "archive bufio builtin bytes cmp compress container context crypto \
    database debug embed encoding errors expvar flag fmt go hash html image index internal io iter \
    log maps math mime net os path plugin reflect regexp runtime slices sort std strconv strings \
    structs sync syscall testing text time tool unicode unique unsafe vendor weak";

/// What the text of a method uses.
pub const OF_METHODS: &str = "asJSON call comma context ctx cursor deep err events io iter linked \
    params part pipe repeat reply s space time";

/// Words that Go people write in capitals.
pub const INITIALISMS: &str = "acl api ascii cpu css dns eof guid html http https id ip json jwt qps \
    ram rpc sla smtp sql ssh ssl tcp tls ttl udp ui uid uri url utf8 uuid vm xml xmpp xsrf xss";

/// Ends of a file name that leave the file out in some systems, or in all but tests.
pub const FILE_ENDS: &str = "test aix android darwin dragonfly freebsd hurd illumos ios js linux nacl \
    netbsd openbsd plan9 solaris wasip1 windows zos unix 386 amd64 arm arm64 loong64 mips mipsle \
    mips64 mips64le ppc64 ppc64le riscv64 s390x wasm sparc64";
