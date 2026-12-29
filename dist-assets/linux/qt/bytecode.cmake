# Compiles the QML of the app to bytecode, and not to C++. That C++ calls functions of Qt that belong to
# one version of it, so the package would stop to work with the next update of the distribution. Bytecode
# that is for another version is ignored, and the QML gets compiled when the app starts.
set(KRTEK_QT_QMLCACHEGEN_ARGUMENTS --only-bytecode)
define_property(TARGET PROPERTY QT_QMLCACHEGEN_ARGUMENTS
    INITIALIZE_FROM_VARIABLE KRTEK_QT_QMLCACHEGEN_ARGUMENTS)
