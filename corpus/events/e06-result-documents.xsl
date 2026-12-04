<xsl:stylesheet version='3.0' xmlns:xsl='http://www.w3.org/1999/XSL/Transform' xmlns:xs='http://www.w3.org/2001/XMLSchema' xmlns:x='urn:x' exclude-result-prefixes='xs'>
<xsl:mode streamable='yes'/>
<xsl:output name='side' method='xml' omit-xml-declaration='yes'/>
<xsl:template match='/'><out><xsl:apply-templates select='cat/*'/></out></xsl:template>
<xsl:template match='*'><r><xsl:value-of select='@id'/></r><xsl:if test='@flag'><xsl:result-document href='side-{@id}.xml' format='side'><side id='{@id}'><xsl:comment>s</xsl:comment></side></xsl:result-document></xsl:if></xsl:template>
</xsl:stylesheet>
