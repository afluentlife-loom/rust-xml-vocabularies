<xsl:stylesheet version='3.0' xmlns:xsl='http://www.w3.org/1999/XSL/Transform' xmlns:xs='http://www.w3.org/2001/XMLSchema' xmlns:x='urn:x' exclude-result-prefixes='xs'>
<xsl:mode streamable='yes'/>
<xsl:template match='/'><out><xsl:for-each select='cat/*'><xsl:element name='e-{position()}' namespace='urn:e{position() mod 2}'><xsl:attribute name='p:a' namespace='urn:p' select='@id'/><xsl:attribute name='plain' select='name()'/></xsl:element><xsl:comment> c <xsl:value-of select='@id'/> </xsl:comment><xsl:processing-instruction name='pi'>d <xsl:value-of select='@id'/></xsl:processing-instruction></xsl:for-each></out></xsl:template>
</xsl:stylesheet>
