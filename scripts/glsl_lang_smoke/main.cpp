#include <neurus_glsl_lang.h>

#include <iostream>
#include <memory>
#include <stdexcept>
#include <string>

namespace {
std::string request(const std::string& json)
{
	std::unique_ptr<char, decltype(&neurus_glsl_free)> response(
		neurus_glsl_request(json.c_str()), &neurus_glsl_free);
	if (!response) throw std::runtime_error("C ABI returned a null response");
	return response.get();
}

std::string quote(const std::string& text)
{
	std::string result = "\"";
	for (char c : text)
	{
		if (c == '\\' || c == '"') result += '\\';
		result += c;
	}
	return result + "\"";
}

// The serialized tree is a JSON array. Extract it without depending on the
// consumer's JSON library, including strings that contain brackets or escapes.
std::string tree(const std::string& response)
{
	const auto key = response.find("\"tree\":");
	if (key == std::string::npos) throw std::runtime_error("Parse response has no AST");
	const auto start = response.find('[', key);
	if (start == std::string::npos) throw std::runtime_error("AST is not an array");
	int depth = 0;
	bool quoted = false, escaped = false;
	for (auto i = start; i < response.size(); ++i)
	{
		const char c = response[i];
		if (quoted)
		{
			if (escaped) escaped = false;
			else if (c == '\\') escaped = true;
			else if (c == '"') quoted = false;
		}
		else if (c == '"') quoted = true;
		else if (c == '[') ++depth;
		else if (c == ']' && --depth == 0) return response.substr(start, i - start + 1);
	}
	throw std::runtime_error("Incomplete AST response");
}
}

int main()
{
	try
	{
		const auto parsed = request(R"({"op":"parse","source":"#version 450\nlayout(location=0) out vec4 color; void main(){color=vec4(1.0);}"})");
		if (parsed.find("\"ok\":true") == std::string::npos) throw std::runtime_error(parsed);
		const auto generated = request("{\"op\":\"generate\",\"tree\":" + quote(tree(parsed)) + "}");
		if (generated.find("\"ok\":true") == std::string::npos
		    || generated.find("main") == std::string::npos)
			throw std::runtime_error(generated);
		const auto invalid = request(R"({"op":"parse","source":"void main( {"})");
		if (invalid.find("\"ok\":false") == std::string::npos)
			throw std::runtime_error("Invalid GLSL did not return a diagnostic");
		std::cout << "GLSL C ABI parse, generation and error handling passed\n";
		return 0;
	}
	catch (const std::exception& error)
	{
		std::cerr << error.what() << '\n';
		return 1;
	}
}
