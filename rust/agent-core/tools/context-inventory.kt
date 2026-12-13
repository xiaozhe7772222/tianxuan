// Fixed Kotlin 2.3.20 PSI reader. Only the parser runs: input files are
// ordinary stdin strings, never compiled, loaded as classes or invoked.
import org.jetbrains.kotlin.cli.jvm.compiler.EnvironmentConfigFiles
import org.jetbrains.kotlin.cli.jvm.compiler.KotlinCoreEnvironment
import org.jetbrains.kotlin.com.intellij.openapi.util.Disposer
import org.jetbrains.kotlin.com.intellij.psi.PsiElement
import org.jetbrains.kotlin.com.intellij.psi.PsiErrorElement
import org.jetbrains.kotlin.config.CompilerConfiguration
import org.jetbrains.kotlin.lexer.KtTokens
import org.jetbrains.kotlin.psi.*

private fun inspect(file: KtFile, tag: String) {
    val text = file.text
    val line = IntArray(text.length + 1)
    line[0] = 1
    for (i in text.indices) line[i + 1] = line[i] + if (text[i] == '\n') 1 else 0
    var sequence = 0
    fun walk(node: PsiElement, owner: KtDeclaration?, parent: Int) {
        check(node !is PsiErrorElement) { "PSI parse error at $tag:${line[node.textOffset]}" }
        var key = parent
        fun emit(kind: String, name: String? = null, type: String? = null, default: String? = null) {
            val id = ++sequence
            if (node is KtDeclaration) key = id
            val range = node.textRange
            val anchor = (node as? KtNamedDeclaration)?.nameIdentifier?.textOffset ?: node.textOffset
            val modifiers = (node as? KtModifierListOwner)?.modifierList?.text
            val fields = listOf(tag, id, parent, line[range.startOffset], line[anchor],
                line[range.endOffset - 1], kind, name, type, default, modifiers)
            println(fields.joinToString("\t") { value ->
                value?.toString()?.replace(Regex("[\\r\\n\\t]+"), " ") ?: "-"
            })
        }
        when (node) {
            is KtPackageDirective -> emit("package",node.fqName.asString())
            is KtImportDirective -> emit("import",node.importedFqName?.asString())
            is KtClass -> emit("class",node.name)
            is KtObjectDeclaration -> emit(if(node.isCompanion()) "companion" else "object",node.name)
            is KtPrimaryConstructor -> emit("constructor",(owner as KtClass).name)
            is KtNamedFunction -> {
                val kind = when {
                    node.annotationEntries.any { it.shortName?.asString() == "Test" } -> "test"
                    node.isLocal -> "local-fn"
                    else -> "function"
                }
                val receiver = node.receiverTypeReference?.let { it.text+"." } ?: ""
                emit(kind,receiver+node.name,node.typeReference?.text)
            }
            is KtProperty -> {
                val kind = when {
                    node.isLocal -> if(node.isVar) "local-var" else "local-val"
                    node.hasModifier(KtTokens.CONST_KEYWORD) -> "constant"
                    node.getter != null -> "computed"
                    else -> "property"
                }
                emit(kind,node.name,node.typeReference?.text,if(node.isLocal) null else node.initializer?.text)
            }
            is KtPropertyAccessor -> emit(if(node.isGetter) "getter" else "setter",node.property.name)
            is KtFunctionLiteral -> emit("lambda")
            is KtDestructuringDeclaration -> emit("destructure")
            is KtDestructuringDeclarationEntry -> emit("binding",node.name,node.typeReference?.text)
            is KtParameter -> {
                val kind = when {
                    node.hasValOrVar() -> "field"
                    node.parent is KtForExpression -> "loop-param"
                    owner is KtNamedFunction -> "param"
                    else -> "lambda-param"
                }
                emit(kind,node.name,node.typeReference?.text,node.defaultValue?.text)
            }
            is KtDeclaration -> error("Unexpected declaration: "+node.javaClass.simpleName)
            is KtIfExpression -> emit("if",if(node.`else`==null) "then" else "then+else")
            is KtWhenExpression -> emit("when")
            is KtWhenEntry -> emit("case",if(node.isElse) "else" else node.conditions.size.toString())
            is KtLoopExpression -> emit("loop",node.javaClass.simpleName)
            is KtReturnExpression -> emit("return",node.getTargetLabel()?.text)
            is KtBreakExpression -> emit("break")
            is KtContinueExpression -> emit("continue")
            is KtThrowExpression -> emit("throw")
            is KtSafeQualifiedExpression -> emit("safe")
            is KtBinaryExpression -> {
                val op = node.operationReference.text
                if (op in listOf("?:","&&","||")) emit("short",op)
            }
            is KtDotQualifiedExpression -> if(tag=="T" && node.receiverExpression.text=="ContextWindowPolicy") {
                val target = node.selectorExpression
                if (target is KtCallExpression) {
                    val args = target.valueArguments.joinToString(",") {
                        it.getArgumentName()?.asName?.asString() ?: "_"
                    }
                    emit("reference",target.calleeExpression?.text,"call",args.ifEmpty { "()" })
                } else emit("reference",target?.text,"member")
            }
            is KtCallExpression -> if(tag=="T") {
                val call = node.calleeExpression?.text
                if (call in listOf("assertTrue","assertFalse","assertEquals")) emit("assert",call)
            }
        }
        for (child in node.children) walk(child, node as? KtDeclaration ?: owner, key)
    }
    walk(file,null,0)
}

// The environment API is version-specific and pinned by SHA-256. No
// resolution, plugins, user configuration or build scripts are needed.
@OptIn(org.jetbrains.kotlin.K1Deprecation::class)
fun main() {
    check(Runtime.version().feature() == 21)
    val sources = System.`in`.readBytes().decodeToString().split('\u0000')
    check(sources.size == 2)
    val resource = Disposer.newDisposable()
    try {
        val environment = KotlinCoreEnvironment.createForProduction(
            resource, CompilerConfiguration(), EnvironmentConfigFiles.JVM_CONFIG_FILES)
        val factory = KtPsiFactory(environment.project, false)
        for ((name, source) in listOf("ContextWindowPolicy", "ContextWindowPolicyTest").zip(sources)) {
            val file = factory.createFile("$name.kt", source)
            check(file.text == source)
            inspect(file,if(name.endsWith("Test")) "T" else "P")
        }
    } finally {
        Disposer.dispose(resource)
    }
}
