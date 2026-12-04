<xsl:stylesheet version='3.0' xmlns:xsl='http://www.w3.org/1999/XSL/Transform' xmlns:xs='http://www.w3.org/2001/XMLSchema' xmlns:x='urn:x' exclude-result-prefixes='xs'>
<xsl:mode streamable='yes'/>
<xsl:template match='/'><a><b><c><xsl:apply-templates select='cat/*'/></c><after/></b></a></xsl:template>
<xsl:template match='*'><d n='{@id}'><xsl:copy-of select='note'/></d></xsl:template>
</xsl:stylesheet>
